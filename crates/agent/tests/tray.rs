//! Das Tray-Icon an einem eigenen Session-Bus (`dbus-daemon`) und einem Ersatz für den
//! StatusNotifierWatcher des Panels: es wartet auf ein Panel, das später kommt, meldet sich nach
//! einem Neustart des Panels erneut an, zeigt den Status und meldet Klicks im Menü. Was ein echtes
//! Panel zeichnet, prüft dieser Test nicht.
#![cfg(target_os = "linux")]

use std::collections::HashMap;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::StreamExt;
use stellwerk_agent::status::{Link, Status};
use stellwerk_agent::tray::text::Language;
use stellwerk_agent::tray::view::{Action, Context};
use stellwerk_agent::tray::{self};
use stellwerk_engine::monitor::Snapshot;
use stellwerk_protocol::status::{FolderStatus, SyncState};
use tokio::sync::{mpsc, watch};
use zbus::{Connection, OwnedVariant, Proxy, Variant, connection::Builder, proxy::CacheProperties};

struct Bus {
    daemon: Child,
    address: String,
    _dir: tempfile::TempDir,
}

impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
    }
}

/// Ein eigener Session-Bus, oder `None`, wo `dbus-daemon` fehlt (nicht in der CI: dort muss der
/// Test laufen).
fn private_bus() -> Option<Bus> {
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("bus");
    let config = dir.path().join("bus.conf");
    std::fs::write(
        &config,
        format!(
            r#"<busconfig>
  <type>session</type>
  <listen>unix:path={}</listen>
  <auth>EXTERNAL</auth>
  <policy context="default">
    <allow send_destination="*" eavesdrop="true"/>
    <allow eavesdrop="true"/>
    <allow own="*"/>
  </policy>
</busconfig>"#,
            socket.display()
        ),
    )
    .unwrap();
    let daemon = match Command::new("dbus-daemon")
        .arg(format!("--config-file={}", config.display()))
        .args(["--nofork", "--nopidfile"])
        .stdout(Stdio::null())
        .spawn()
    {
        Ok(daemon) => daemon,
        Err(err) if std::env::var_os("CI").is_none() => {
            eprintln!("skipped: no dbus-daemon ({err})");
            return None;
        }
        Err(err) => panic!("CI needs dbus-daemon: {err}"),
    };
    for _ in 0..100 {
        if Path::new(&socket).exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Some(Bus {
        daemon,
        address: format!("unix:path={}", socket.display()),
        _dir: dir,
    })
}

/// Steht für das Panel: merkt sich, wer sich anmeldete.
struct Watcher(mpsc::UnboundedSender<String>);

#[zbus::interface(name = "org.kde.StatusNotifierWatcher")]
impl Watcher {
    fn register_status_notifier_item(&self, service: String) {
        let _ = self.0.send(service);
    }
}

async fn panel(bus: &Bus) -> (Connection, mpsc::UnboundedReceiver<String>) {
    let (tx, rx) = mpsc::unbounded_channel();
    let connection = Builder::address(bus.address.as_str())
        .name("org.kde.StatusNotifierWatcher")
        .serve_at("/StatusNotifierWatcher", Watcher(tx))
        .build()
        .await
        .unwrap();
    (connection, rx)
}

async fn within<T>(what: &str, future: impl Future<Output = T>) -> T {
    tokio::time::timeout(Duration::from_secs(10), future)
        .await
        .unwrap_or_else(|_| panic!("timed out: {what}"))
}

async fn proxy<'a>(
    connection: &Connection,
    item: &str,
    path: &'a str,
    interface: &'a str,
) -> Proxy<'a> {
    zbus::proxy::Builder::new(connection)
        .destination(item.to_string())
        .path(path)
        .interface(interface)
        .cache_properties(CacheProperties::No)
        .build()
        .await
        .unwrap()
}

type ToolTip = (String, Vec<(i32, i32, Vec<u8>)>, String, String);
type Properties = HashMap<String, OwnedVariant>;

fn label(properties: &Properties) -> Option<String> {
    properties
        .get("label")
        .and_then(|v| String::try_from(v.clone()).ok())
}

fn context() -> Context {
    Context {
        server: "https://sync.example.org".into(),
        device: "laptop".into(),
        version: "0.1.15".into(),
        language: Language::German,
    }
}

/// Was das Icon vor der ersten Verbindung zeigt.
async fn shows_the_first_state(icon: &Proxy<'_>) {
    let pixmaps: Vec<(i32, i32, Vec<u8>)> = icon.get_property("IconPixmap").await.unwrap();
    assert!(
        pixmaps
            .iter()
            .any(|(w, h, data)| *w == 22 && *h == 22 && data.len() == 22 * 22 * 4)
    );
    assert_eq!(
        icon.get_property::<String>("Status").await.unwrap(),
        "Active"
    );
    assert!(icon.get_property::<bool>("ItemIsMenu").await.unwrap());
    let tip: ToolTip = icon.get_property("ToolTip").await.unwrap();
    assert!(tip.3.starts_with("Verbinde mit"), "{}", tip.3);
}

/// Ein Ordner mit Fehler zieht die Aufmerksamkeit auf sich, bis er behoben ist.
async fn an_error_draws_attention(
    icon: &Proxy<'_>,
    status: &watch::Sender<Status>,
    snapshot: &watch::Sender<Snapshot>,
) {
    let mut statuses = icon.receive_signal("NewStatus").await.unwrap();
    status.send_modify(|s| {
        s.link = Link::Connected;
        s.labels.insert("st-fotos".into(), "Fotos & Videos".into());
    });
    snapshot.send_modify(|s| {
        s.folders.push(FolderStatus {
            folder: "st-fotos".into(),
            state: SyncState::Error,
            error: Some("folder path missing".into()),
            ..FolderStatus::default()
        });
    });
    let signal = within("NewStatus", statuses.next()).await.unwrap();
    assert_eq!(
        signal.body().deserialize::<String>().unwrap(),
        "NeedsAttention"
    );
    let tip: ToolTip = icon.get_property("ToolTip").await.unwrap();
    assert!(
        tip.3.contains("Fotos &amp; Videos: folder path missing"),
        "{}",
        tip.3
    );
}

async fn click(menu: &Proxy<'_>, id: i32) {
    let () = menu
        .call("Event", &(id, "clicked", Variant::from(0i32), 0u32))
        .await
        .unwrap();
}

/// Das Menü: sein Aufbau lässt sich lesen, und nur ein Klick auf einen Eintrag mit Aktion
/// erreicht den Agenten.
async fn the_menu_reports_clicks(menu: &Proxy<'_>, clicks: &Mutex<Vec<Action>>) {
    let (revision, (root, _, children)): (u32, (i32, Properties, Vec<OwnedVariant>)) = menu
        .call("GetLayout", &(0i32, -1i32, Vec::<String>::new()))
        .await
        .unwrap();
    assert!(revision > 1, "the folder changed the menu");
    assert_eq!(root, 0);
    assert!(!children.is_empty());
    let entries: Vec<(i32, Properties)> = menu
        .call("GetGroupProperties", &(Vec::<i32>::new(), vec!["label"]))
        .await
        .unwrap();
    let id_of = |wanted: &str| {
        entries
            .iter()
            .find(|(_, p)| label(p).as_deref() == Some(wanted))
            .map(|(id, _)| *id)
            .unwrap_or_else(|| panic!("no {wanted} in {entries:?}"))
    };
    id_of("Fotos & Videos – Fehler");
    click(menu, id_of("Fehler: Fotos & Videos")).await;
    click(menu, id_of("Gerät: laptop")).await;
    assert_eq!(*clicks.lock().unwrap(), [Action::OpenServer]);
}

#[tokio::test]
async fn the_icon_follows_the_panel_and_the_status() {
    let Some(bus) = private_bus() else { return };
    let (status_tx, status_rx) = watch::channel(Status::default());
    let (snapshot_tx, snapshot_rx) = watch::channel(Snapshot::default());
    let clicks = Arc::new(Mutex::new(vec![]));
    let seen = clicks.clone();
    let clicked: tray::Clicked = Arc::new(move |action, _| seen.lock().unwrap().push(action));
    // Der Dienst startet vor dem Panel: das Icon wartet, ohne Fehler.
    let builder = Builder::address(bus.address.as_str());
    let running = tokio::spawn(tray::run(
        builder,
        status_rx,
        snapshot_rx,
        context(),
        clicked,
    ));
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!running.is_finished(), "the tray gave up without a panel");

    let (watcher, mut registered) = panel(&bus).await;
    let item = within("registration", registered.recv()).await.unwrap();
    assert!(item.starts_with("org.kde.StatusNotifierItem-"), "{item}");

    let client = Builder::address(bus.address.as_str())
        .build()
        .await
        .unwrap();
    let icon = proxy(
        &client,
        &item,
        "/StatusNotifierItem",
        "org.kde.StatusNotifierItem",
    )
    .await;
    shows_the_first_state(&icon).await;
    an_error_draws_attention(&icon, &status_tx, &snapshot_tx).await;
    let menu = proxy(&client, &item, "/MenuBar", "com.canonical.dbusmenu").await;
    the_menu_reports_clicks(&menu, &clicks).await;

    // Das Panel startet neu: das Icon meldet sich erneut an.
    watcher.close().await.unwrap();
    let (_watcher, mut registered) = panel(&bus).await;
    let again = within("registering again", registered.recv()).await;
    assert_eq!(again.unwrap(), item);

    // Der Agent endet: das Icon mit ihm.
    drop(status_tx);
    within("the tray to end", running).await.unwrap().unwrap();
}

#[tokio::test]
async fn without_a_bus_the_tray_ends_at_once() {
    let (_status_tx, status) = watch::channel(Status::default());
    let (_snapshot_tx, snapshot) = watch::channel(Snapshot::default());
    let builder = Builder::address("unix:path=/nonexistent/stellwerk-test-bus");
    let ended = within(
        "the tray to give up",
        tray::run(builder, status, snapshot, context(), Arc::new(|_, _| {})),
    )
    .await;
    assert!(ended.is_err());
}
