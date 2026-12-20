//! Das Tray-Icon unter Linux: ein StatusNotifierItem auf dem Session-Bus, darum ohne GUI-Toolkit.
//! Es zeigt den [`Status`] des Agenten und den [`Snapshot`] seines Syncthing in Icon und Tooltip
//! und bietet ein kleines Menü. Es ist optional: ohne Session-Bus (ein Systemdienst, eine Kiste
//! ohne Anmeldung) oder ohne Panel, das solche Items zeigt (GNOME ohne die
//! AppIndicator-Erweiterung), läuft der Agent wie zuvor. Es folgt nur den Änderungen von Status,
//! Snapshot und Watcher; es pollt nie.

mod icon;
mod item;
mod menu;
pub mod text;
pub mod view;
mod watcher;

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, PoisonError, RwLock, RwLockReadGuard};
use std::time::Duration;

use stellwerk_engine::monitor::Snapshot;
use tokio::sync::watch;
use tokio::task::JoinSet;
use zbus::{Connection, connection::Builder, object_server::SignalEmitter};

use self::item::Item;
use self::menu::{Menu, Node};
use self::view::{Action, Context, View, view};
use crate::status::Status;

/// Was gerade auf dem Bus steht; die Schnittstellen lesen es, die Schleife in [`run`] ersetzt es.
pub struct Shown {
    view: View,
    menu: Vec<Node>,
    revision: u32,
}

type Shared = Arc<RwLock<Shown>>;

/// Liest, was gezeigt wird. Eine Panik beim Schreiben lässt einen gültigen alten Stand zurück,
/// darum zählt die Vergiftung des Locks nicht.
fn read(shared: &Shared) -> RwLockReadGuard<'_, Shown> {
    shared.read().unwrap_or_else(PoisonError::into_inner)
}

/// Was ein Klick auf einen Eintrag tut; bekommt die Verbindung zum Bus für das Desktop-Portal.
pub type Clicked = Arc<dyn Fn(Action, Connection) + Send + Sync>;

/// Mehrere Änderungen kurz nacheinander (ein Ordner, der Datei um Datei holt) werden ein Update.
const SETTLE: Duration = Duration::from_millis(300);

/// Startet das Tray-Icon des Dienstes als Aufgabe in `tasks`, die mit dem Agenten endet.
pub fn spawn(
    tasks: &mut JoinSet<()>,
    status: watch::Receiver<Status>,
    snapshot: watch::Receiver<Snapshot>,
    context: Context,
) {
    let clicked = clicks(context.server.clone());
    tasks.spawn(async move {
        if let Err(err) = run(Builder::session(), status, snapshot, context, clicked).await {
            tracing::info!("no tray icon: {err}");
        }
    });
}

fn clicks(server: String) -> Clicked {
    let runtime = tokio::runtime::Handle::current();
    Arc::new(move |action, connection| match action {
        Action::OpenServer => {
            runtime.spawn(open(connection, server.clone()));
        }
    })
}

#[zbus::proxy(
    interface = "org.freedesktop.portal.OpenURI",
    default_service = "org.freedesktop.portal.Desktop",
    default_path = "/org/freedesktop/portal/desktop"
)]
trait OpenUri {
    #[zbus(name = "OpenURI")]
    fn open_uri(
        &self,
        parent_window: &str,
        uri: &str,
        options: std::collections::HashMap<&str, zbus::Variant<'_>>,
    ) -> zbus::Result<zbus::OwnedObjectPath>;
}

/// Öffnet die Oberfläche des Servers im Browser: über das Desktop-Portal, das in der grafischen
/// Sitzung läuft (der Dienst kann vor ihr gestartet sein, ohne ihr Display), sonst mit `xdg-open`.
async fn open(connection: Connection, url: String) {
    let portal = async {
        OpenUriProxy::new(&connection)
            .await?
            .open_uri("", &url, Default::default())
            .await
    };
    if let Err(err) = portal.await {
        tracing::info!("opening {url} through the portal: {err}; trying xdg-open");
        if let Err(err) = tokio::process::Command::new("xdg-open").arg(&url).spawn() {
            tracing::warn!("opening {url}: {err}");
        }
    }
}

fn shown(view: View) -> Shown {
    Shown {
        menu: menu::flatten(&view.menu),
        view,
        revision: 1,
    }
}

/// Der Name auf dem Bus, eindeutig auch für mehrere Agenten in einem Prozess (Tests).
fn bus_name() -> String {
    static NEXT: AtomicU32 = AtomicU32::new(1);
    let instance = NEXT.fetch_add(1, Ordering::Relaxed);
    format!(
        "org.kde.StatusNotifierItem-{}-{instance}",
        std::process::id()
    )
}

/// Stellt das Icon auf den Bus, mit dem `builder` verbindet, und hält es im Takt mit `status`
/// und `snapshot`, bis einer davon oder der Bus verschwindet.
pub async fn run(
    builder: Builder<'static>,
    mut status: watch::Receiver<Status>,
    mut snapshot: watch::Receiver<Snapshot>,
    context: Context,
    clicked: Clicked,
) -> zbus::Result<()> {
    let first = view(
        &status.borrow_and_update(),
        &snapshot.borrow_and_update(),
        &context,
    );
    let shared: Shared = Arc::new(RwLock::new(shown(first)));
    let name = bus_name();
    let connection = builder
        .name(name.clone())
        .serve_at(
            item::PATH,
            Item {
                shown: shared.clone(),
            },
        )
        .serve_at(
            menu::PATH,
            Menu {
                shown: shared.clone(),
                clicked,
            },
        )
        .build()
        .await?;
    let follow = watcher::follow(&connection, &name);
    let update = async {
        loop {
            let changed = tokio::select! {
                changed = status.changed() => changed,
                changed = snapshot.changed() => changed,
            };
            if changed.is_err() {
                return Ok(());
            }
            tokio::time::sleep(SETTLE).await;
            let next = view(
                &status.borrow_and_update(),
                &snapshot.borrow_and_update(),
                &context,
            );
            if let Err(err) = publish(&connection, &shared, next).await {
                tracing::debug!("tray: {err}");
            }
        }
    };
    tokio::select! {
        ended = follow => ended,
        ended = update => ended,
    }
}

/// Ersetzt, was gezeigt wird, und sagt dem Panel, was sich änderte.
async fn publish(connection: &Connection, shared: &Shared, next: View) -> zbus::Result<()> {
    let (before, revision) = {
        let mut shown = shared.write().unwrap_or_else(PoisonError::into_inner);
        if shown.view == next {
            return Ok(());
        }
        let before = shown.view.clone();
        if before.menu != next.menu {
            shown.menu = menu::flatten(&next.menu);
            shown.revision += 1;
        }
        shown.view = next.clone();
        (before, shown.revision)
    };
    let icon = SignalEmitter::new(connection, item::PATH)?;
    if before.look != next.look {
        Item::new_icon(&icon).await?;
        Item::new_attention_icon(&icon).await?;
    }
    if before.attention != next.attention {
        Item::new_status(&icon, item::status(&next)).await?;
    }
    if (&before.title, &before.description) != (&next.title, &next.description) {
        Item::new_tool_tip(&icon).await?;
    }
    if before.menu != next.menu {
        let menu = SignalEmitter::new(connection, menu::PATH)?;
        Menu::layout_updated(&menu, revision, 0).await?;
    }
    Ok(())
}
