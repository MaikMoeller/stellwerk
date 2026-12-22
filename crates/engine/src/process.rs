//! Starts and stops a Syncthing that belongs to Stellwerk alone.
//!
//! Own `--home`, GUI and API only on 127.0.0.1 with a random port and a fresh API key, no
//! auto-upgrade, no usage reporting. Ports are always picked by the OS, never Syncthing's
//! standard ports 8384 and 22000, so a Syncthing the user runs is left alone.

use std::net::{Ipv4Addr, TcpListener};
use std::path::{Path, PathBuf};
use std::process::{ExitStatus, Stdio};
use std::time::Duration;

use rand::RngExt;
use rand::distr::Alphanumeric;
use tokio::process::{Child, Command};

use crate::client::Client;
use crate::error::{Error, Result, io_at};

/// Syncthing's defaults for the GUI and for sync connections; never used here.
pub const STANDARD_PORTS: [u16; 2] = [8384, 22000];

/// So viele Minuten darf Syncthing bis zu seiner API brauchen.
const STARTUP_MINUTES: u64 = 30;
const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(15);
const LOG_FILE: &str = "stellwerk-syncthing.log";

#[derive(Debug, Clone)]
pub struct SpawnOptions {
    pub binary: PathBuf,
    /// Configuration, keys and database.
    pub home: PathBuf,
    /// Where Syncthing accepts sync connections, e.g. `tcp://127.0.0.1:41234`. Only written
    /// into a new `config.xml`; a home that has one keeps its address, so a port picked here
    /// matters on the first start only.
    pub listen_address: String,
    /// Global and local discovery, relays and NAT traversal.
    pub discovery: bool,
}

impl SpawnOptions {
    /// Sync connections only on 127.0.0.1 with a random port and no discovery: for tests and
    /// for several instances on one machine.
    pub fn isolated(binary: PathBuf, home: PathBuf) -> Result<Self> {
        Ok(Self {
            binary,
            home,
            listen_address: format!("tcp://127.0.0.1:{}", free_port()?),
            discovery: false,
        })
    }
}

/// A running Syncthing; killed when dropped.
#[derive(Debug)]
pub struct Instance {
    child: Child,
    client: Client,
    listen_address: String,
    home: PathBuf,
}

impl Instance {
    pub fn client(&self) -> &Client {
        &self.client
    }

    /// The sync address other devices dial, as given in [`SpawnOptions`]: true for a home
    /// started fresh, not necessarily for one that already had a `config.xml`.
    pub fn listen_address(&self) -> &str {
        &self.listen_address
    }

    pub fn home(&self) -> &Path {
        &self.home
    }

    /// Completes when Syncthing has exited, after a crash or a restart asked for over the API:
    /// it runs with `--no-restart`, so a caller that should keep syncing has to start it again.
    /// Cancel-safe, for use in `select!`.
    pub async fn exited(&mut self) -> Result<ExitStatus> {
        self.child.wait().await.map_err(io_at(&self.home))
    }

    /// Asks Syncthing to shut down and kills it if it does not.
    pub async fn stop(mut self) -> Result<()> {
        let asked = self.client.shutdown().await.is_ok();
        let exited = asked
            && tokio::time::timeout(SHUTDOWN_TIMEOUT, self.child.wait())
                .await
                .is_ok();
        if !exited {
            self.child.kill().await.map_err(io_at(&self.home))?;
        }
        Ok(())
    }
}

/// Starts Syncthing and waits until its API answers. A home without `config.xml` gets one with
/// the options above; an existing one is kept, only GUI address and API key are set anew.
pub async fn start(options: &SpawnOptions) -> Result<Instance> {
    let home = &options.home;
    std::fs::create_dir_all(home).map_err(io_at(home))?;
    let config = home.join("config.xml");
    if !config.exists() {
        let xml = seed_config(&options.listen_address, options.discovery);
        std::fs::write(&config, xml).map_err(io_at(&config))?;
    }

    let gui = format!("http://127.0.0.1:{}", free_port()?);
    let api_key = random_key();
    let log_path = rotate_log(home)?;
    let log = std::fs::File::create(&log_path).map_err(io_at(&log_path))?;
    let log_err = log.try_clone().map_err(io_at(&log_path))?;

    let child = Command::new(&options.binary)
        .arg("serve")
        .arg("--home")
        .arg(home)
        .args(["--no-browser", "--no-restart", "--no-upgrade"])
        // In the environment, not in argv, which every local user can read (`ps`); same
        // options as --gui-address/--gui-apikey (cmd/syncthing/main.go, `serveCmd`).
        .env("STGUIADDRESS", &gui)
        .env("STGUIAPIKEY", &api_key)
        .env("STNOUPGRADE", "1")
        // Der Prozess selbst statt eines Aufpassers, der Syncthing als Kind startet
        // (cmd/syncthing/main.go, `InternalInnerProcess`): Beim Beenden des Aufpassers liefe das
        // Kind weiter und hielte die Sperre auf `home`. Er startete es nach einem Absturz neu, was
        // --no-restart ohnehin abstellt.
        .env("STMONITORED", "yes")
        .stdin(Stdio::null())
        .stdout(log)
        .stderr(log_err)
        .kill_on_drop(true)
        .spawn()
        .map_err(io_at(&options.binary))?;

    let client = Client::new(gui.parse().expect("valid GUI URL"), api_key);
    let mut instance = Instance {
        child,
        client,
        listen_address: options.listen_address.clone(),
        home: home.clone(),
    };
    wait_until_ready(&mut instance).await?;
    Ok(instance)
}

/// Wartet, solange Syncthing läuft: Vor der API passt es nach einem Update seine Datenbank an, in
/// einer Transaktion je Datenbank, eine für jeden Ordner (internal/db/sqlite/basedb.go,
/// `openBase`). Es dabei zu beenden verwirft die laufende: Dauert ein Ordner länger als die Frist,
/// käme er nie durch.
async fn wait_until_ready(instance: &mut Instance) -> Result<()> {
    let Instance {
        child,
        client,
        home,
        ..
    } = instance;
    tokio::select! {
        status = child.wait() => {
            let status = status.map_err(io_at(&*home))?;
            Err(Error::Startup(format!("exited with {status}\n{}", log_tail(home))))
        }
        () = answers(client) => Ok(()),
        () = report_waiting(home) => Err(Error::Startup(format!(
            "API did not answer within {} min\n{}",
            STARTUP_MINUTES,
            log_tail(home)
        ))),
    }
}

/// Completes as soon as the API answers.
async fn answers(client: &Client) {
    while client.ping().await.is_err() {
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// Meldet jede Minute, dass Syncthing noch startet; endet nach [`STARTUP_MINUTES`].
async fn report_waiting(home: &Path) {
    for minutes in 1..=STARTUP_MINUTES {
        tokio::time::sleep(Duration::from_secs(60)).await;
        tracing::info!(
            minutes,
            log = %home.join(LOG_FILE).display(),
            "Syncthing is still starting, probably migrating its database; waiting"
        );
    }
}

/// The path of a fresh log; the one of the previous run is kept as `….log.1`, so the log of
/// a crash survives the restart that follows it.
fn rotate_log(home: &Path) -> Result<PathBuf> {
    let log = home.join(LOG_FILE);
    if log.exists() {
        let previous = home.join(format!("{LOG_FILE}.1"));
        std::fs::rename(&log, &previous).map_err(io_at(&log))?;
    }
    Ok(log)
}

fn log_tail(home: &Path) -> String {
    let log = std::fs::read_to_string(home.join(LOG_FILE)).unwrap_or_default();
    let start = log.len().saturating_sub(4000);
    log.get(start..).unwrap_or(&log).to_string()
}

/// Completes on Ctrl-C, and on SIGTERM where there is one (Docker, systemd), so that
/// Syncthing is shut down cleanly instead of being killed.
pub async fn shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        match signal(SignalKind::terminate()) {
            Ok(mut terminate) => {
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => {}
                    _ = terminate.recv() => {}
                }
            }
            Err(_) => {
                let _ = tokio::signal::ctrl_c().await;
            }
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}

/// The first `config.xml`. Syncthing fills in defaults for everything left out
/// (lib/config/config.go, `ReadXML`) and creates keys on first start.
pub fn seed_config(listen_address: &str, discovery: bool) -> String {
    format!(
        r#"<configuration version="{version}">
    <options>
        <listenAddress>{listen}</listenAddress>
        <globalAnnounceEnabled>{discovery}</globalAnnounceEnabled>
        <localAnnounceEnabled>{discovery}</localAnnounceEnabled>
        <relaysEnabled>{discovery}</relaysEnabled>
        <natEnabled>{discovery}</natEnabled>
        <urAccepted>-1</urAccepted>
        <autoUpgradeIntervalH>0</autoUpgradeIntervalH>
        <crashReportingEnabled>false</crashReportingEnabled>
        <startBrowser>false</startBrowser>
    </options>
</configuration>
"#,
        version = SYNCTHING_CONFIG_VERSION,
        listen = xml_escape(listen_address),
    )
}

/// `CurrentVersion` in lib/config/config.go of the pinned release.
const SYNCTHING_CONFIG_VERSION: u32 = 52;

fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// A free port on 127.0.0.1 chosen by the OS, never one of [`STANDARD_PORTS`].
pub fn free_port() -> Result<u16> {
    loop {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(io_at("127.0.0.1:0"))?;
        let port = listener.local_addr().map_err(io_at("127.0.0.1:0"))?.port();
        if !STANDARD_PORTS.contains(&port) {
            return Ok(port);
        }
    }
}

fn random_key() -> String {
    rand::rng()
        .sample_iter(&Alphanumeric)
        .take(32)
        .map(char::from)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seed_config_listens_where_told_and_reports_nothing() {
        let xml = seed_config("tcp://127.0.0.1:41000", false);
        assert!(xml.contains("<listenAddress>tcp://127.0.0.1:41000</listenAddress>"));
        assert!(xml.contains("<globalAnnounceEnabled>false</globalAnnounceEnabled>"));
        assert!(xml.contains("<urAccepted>-1</urAccepted>"));
        assert!(xml.contains("<autoUpgradeIntervalH>0</autoUpgradeIntervalH>"));
    }

    #[test]
    fn free_ports_are_never_the_standard_ones() {
        for _ in 0..20 {
            assert!(!STANDARD_PORTS.contains(&free_port().unwrap()));
        }
    }

    #[test]
    fn the_previous_log_is_kept_once() {
        let home = tempfile::tempdir().unwrap();
        let write = |text: &str| std::fs::write(rotate_log(home.path()).unwrap(), text).unwrap();
        write("first run");
        write("crashed run");
        write("this run");
        let read = |name: &str| std::fs::read_to_string(home.path().join(name)).unwrap();
        assert_eq!(read(LOG_FILE), "this run");
        assert_eq!(read(&format!("{LOG_FILE}.1")), "crashed run");
    }

    #[test]
    fn api_keys_are_random() {
        assert_ne!(random_key(), random_key());
        assert_eq!(random_key().len(), 32);
    }

    /// Dauert eine Migration der Datenbank länger als 5 s, antwortet Syncthing auf jeden Pfad mit
    /// 200 und diesem Text (cmd/syncthing/main.go, `migratingAPI`); die API gibt es da noch nicht.
    #[tokio::test]
    async fn the_page_shown_during_a_migration_is_not_the_api() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move {
            for body in [
                "*** Database migration in progress ***\n\n",
                r#"{"ping":"pong"}"#,
            ] {
                let (mut socket, _) = listener.accept().await.unwrap();
                let _ = socket.read(&mut [0; 1024]).await.unwrap();
                let length = body.len();
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n"
                );
                socket.write_all(head.as_bytes()).await.unwrap();
                socket.write_all(body.as_bytes()).await.unwrap();
            }
        });
        let client = Client::new(url.parse().unwrap(), "key");
        assert!(client.ping().await.is_err(), "the page of the migration");
        client.ping().await.unwrap();
    }

    /// Ein Programm, das läuft und nie eine API öffnet. Die Shell schreibt es, damit in diesem
    /// Prozess keine Datei zum Schreiben offen ist, während ein anderer Test ein Programm startet
    /// (sonst „Text file busy“).
    #[cfg(unix)]
    fn silent_syncthing(dir: &Path) -> PathBuf {
        let binary = dir.join("syncthing");
        let script = r#"printf '#!/bin/sh\nexec sleep 3600\n' > "$0" && chmod +x "$0""#;
        let written = std::process::Command::new("sh")
            .args(["-c", script])
            .arg(&binary)
            .status()
            .unwrap();
        assert!(written.success());
        binary
    }

    /// Eine Migration der Datenbank läuft, bevor es die API gibt; wer Syncthing dabei beendet,
    /// macht sie rückgängig.
    #[cfg(unix)]
    #[tokio::test(start_paused = true)]
    async fn a_syncthing_that_still_runs_gets_half_an_hour() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        let options = SpawnOptions::isolated(silent_syncthing(dir.path()), home).unwrap();
        let starting = start(&options);
        tokio::pin!(starting);
        let early = tokio::time::timeout(Duration::from_secs(29 * 60), &mut starting).await;
        assert!(early.is_err(), "gave up early: {early:?}");
        let late = tokio::time::timeout(Duration::from_secs(2 * 60), &mut starting).await;
        assert!(matches!(late, Ok(Err(Error::Startup(_)))), "{late:?}");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_syncthing_that_exits_fails_at_once() {
        let dir = tempfile::tempdir().unwrap();
        let options = SpawnOptions::isolated("false".into(), dir.path().join("home")).unwrap();
        let ended = tokio::time::timeout(Duration::from_secs(20), start(&options)).await;
        let Ok(Err(Error::Startup(reason))) = ended else {
            panic!("{ended:?}");
        };
        assert!(reason.contains("exited with"), "{reason}");
    }
}
