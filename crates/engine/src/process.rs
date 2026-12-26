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
use reqwest::Method;
use serde::{Deserialize, Serialize};
use tokio::process::{Child, Command};

use crate::atomic::{is_written, write_atomically};
use crate::client::Client;
use crate::error::{Error, Result, io_at};

mod output_log;

/// Syncthing's defaults for the GUI and for sync connections; never used here.
pub const STANDARD_PORTS: [u16; 2] = [8384, 22000];

/// So viele Minuten darf Syncthing bis zu seiner API brauchen.
const STARTUP_MINUTES: u64 = 30;
const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(15);

/// `CREATE_NO_WINDOW` (Process Creation Flags, winbase.h): Ein Konsolenprogramm, das ein Programm
/// ohne Konsole startet, öffnete sonst ein Fenster.
#[cfg(windows)]
pub const NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone)]
pub struct SpawnOptions {
    pub binary: PathBuf,
    /// Configuration, keys and database.
    pub home: PathBuf,
    /// Where Syncthing accepts sync connections, e.g. `tcp://127.0.0.1:41234`. Only written
    /// into a new `config.xml`; a home that has one keeps its address, so a port picked here
    /// matters on the first start only. [`Instance::listen_on`] changes it afterwards.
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

/// The part of `/rest/config/options` that [`Instance::listen_on`] sets
/// (lib/config/optionsconfiguration.go).
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListenOptions {
    listen_addresses: Vec<String>,
}

/// A running Syncthing; killed when dropped.
#[derive(Debug)]
pub struct Instance {
    child: Child,
    client: Client,
    listen_address: String,
    home: PathBuf,
    log: output_log::Copying,
}

impl Instance {
    pub fn client(&self) -> &Client {
        &self.client
    }

    /// The sync address other devices dial, as given in [`SpawnOptions`] or to
    /// [`Self::listen_on`]: true for a home started fresh or after `listen_on`, not necessarily
    /// for one that already had a `config.xml`.
    pub fn listen_address(&self) -> &str {
        &self.listen_address
    }

    pub fn home(&self) -> &Path {
        &self.home
    }

    /// Nimmt Verbindungen ab jetzt nur noch auf `address` an, auch wenn in einer vorhandenen
    /// `config.xml` eine andere steht. Syncthing übernimmt das ohne Neustart
    /// (lib/connections/service.go, `CommitConfiguration`).
    pub async fn listen_on(&mut self, address: &str) -> Result<()> {
        let path = ["rest", "config", "options"];
        let options: ListenOptions = self.client.get_json(&path).await?;
        if options.listen_addresses != [address] {
            let wanted = ListenOptions {
                listen_addresses: vec![address.to_string()],
            };
            let url = self.client.url(&path);
            self.client
                .send_to(Method::PATCH, url, |request| request.json(&wanted))
                .await?;
            tracing::warn!(
                address,
                before = ?options.listen_addresses,
                "Syncthing listened on another address until now; it is replaced"
            );
        }
        self.listen_address = address.to_string();
        Ok(())
    }

    /// Completes when Syncthing has exited, after a crash or a restart asked for over the API:
    /// it runs with `--no-restart`, so a caller that should keep syncing has to start it again.
    /// Cancel-safe, for use in `select!`. Der Grund eines Absturzes steht dann schon im Log.
    pub async fn exited(&mut self) -> Result<ExitStatus> {
        let status = self.child.wait().await.map_err(io_at(&self.home))?;
        self.log.finished().await;
        Ok(status)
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
        self.log.finished().await;
        Ok(())
    }
}

/// Starts Syncthing and waits until its API answers. A home without `config.xml` gets one with
/// the options above; an existing one is kept, only GUI address and API key are set anew.
pub async fn start(options: &SpawnOptions) -> Result<Instance> {
    let home = &options.home;
    std::fs::create_dir_all(home).map_err(io_at(home))?;
    let config = home.join("config.xml");
    if !is_written(&config) {
        let xml = seed_config(&options.listen_address, options.discovery);
        write_atomically(&config, xml.as_bytes(), false)?;
    }

    // Eine vorhandene kann auf einer anderen Adresse lauschen als `options`.
    let written = std::fs::read_to_string(&config).map_err(io_at(&config))?;
    let taken = listen_ports(&written, &options.listen_address);
    let gui = format!("http://127.0.0.1:{}", api_port(&taken, free_port)?);
    let api_key = random_key();
    let (output, log) = output_log::start(home)?;
    let errors = output.try_clone().map_err(io_at(home))?;

    let mut command = Command::new(&options.binary);
    // Auch sein Strg-C bekommt es damit nicht mehr aus der Konsole des Agenten; beendet wird es
    // über seine API ([`Instance::stop`]).
    #[cfg(windows)]
    command.creation_flags(NO_WINDOW);
    command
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
        .stdout(output)
        .stderr(errors)
        .kill_on_drop(true);
    let child = command.spawn().map_err(io_at(&options.binary))?;
    // Es hält die Enden der Leitung zum Log; solange sie offen sind, endet das Log nicht.
    drop(command);

    let client = Client::new(gui.parse().expect("valid GUI URL"), api_key);
    let mut instance = Instance {
        child,
        client,
        listen_address: options.listen_address.clone(),
        home: home.clone(),
        log,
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
        log,
        ..
    } = instance;
    tokio::select! {
        status = child.wait() => {
            let status = status.map_err(io_at(&*home))?;
            log.finished().await;
            Err(Error::Startup(why_it_exited(status, home, &output_log::tail(home))))
        }
        () = answers(client) => Ok(()),
        () = report_waiting(home) => Err(Error::Startup(format!(
            "API did not answer within {} min\n{}",
            STARTUP_MINUTES,
            output_log::tail(home)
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
            log = %home.join(output_log::FILE).display(),
            "Syncthing is still starting, probably migrating its database; waiting"
        );
    }
}

/// Warum der Start scheiterte. Hält ein anderes Syncthing die Sperre auf `home`, etwa weil sein
/// Agent hart beendet wurde, hilft kein neuer Versuch; beenden muss es jemand, der weiß, wem es
/// gehört. Der Text im Log ist aus cmd/syncthing/main.go, `syncthingMain`.
fn why_it_exited(status: ExitStatus, home: &Path, log: &str) -> String {
    let in_use = log.contains("Failed to acquire lock: is another Syncthing");
    let hint = if in_use {
        format!(
            "another Syncthing still runs with {}, probably left behind by a run that was killed; it has to end first\n",
            home.display()
        )
    } else {
        String::new()
    };
    format!("{hint}exited with {status}\n{log}")
}

/// Completes on Ctrl-C, when the console window closes (Windows) and on SIGTERM where there is one
/// (Docker, systemd), so that Syncthing is shut down cleanly instead of being killed.
///
/// Listens from the call on, not from the first poll: a stop in between would end the process at
/// once. Call it in a Tokio runtime, before starting what has to be stopped.
#[cfg(unix)]
pub fn shutdown_signal() -> impl Future<Output = ()> {
    use tokio::signal::unix::{Signal, SignalKind, signal};
    async fn received(signal: std::io::Result<Signal>) {
        match signal {
            Ok(mut signal) => drop(signal.recv().await),
            Err(_) => std::future::pending().await,
        }
    }
    let interrupt = signal(SignalKind::interrupt());
    let terminate = signal(SignalKind::terminate());
    async move {
        tokio::select! {
            () = received(interrupt) => {}
            () = received(terminate) => {}
        }
    }
}

/// Wie unter Unix ab dem Aufruf. Syncthing hat keine Konsole (`NO_WINDOW`): Schließt jemand das
/// Fenster des Agenten, erfährt es das nur von ihm.
#[cfg(windows)]
pub fn shutdown_signal() -> impl Future<Output = ()> {
    use tokio::signal::windows::{ctrl_c, ctrl_close};
    let interrupt = ctrl_c();
    let closed = ctrl_close();
    let interrupted = async move {
        match interrupt {
            Ok(mut interrupt) => drop(interrupt.recv().await),
            Err(_) => std::future::pending().await,
        }
    };
    let window_closed = async move {
        match closed {
            Ok(mut closed) => drop(closed.recv().await),
            Err(_) => std::future::pending().await,
        }
    };
    async move {
        tokio::select! {
            () = interrupted => {}
            () = window_closed => {}
        }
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

/// Ein freier Port für die API, auf dem Syncthing nicht schon Verbindungen annimmt: Es öffnet
/// beide, und am zweiten scheitert der Start.
fn api_port(taken: &[u16], mut free: impl FnMut() -> Result<u16>) -> Result<u16> {
    loop {
        let port = free()?;
        if !taken.contains(&port) {
            return Ok(port);
        }
    }
}

/// Die Ports, auf denen Syncthing laut seiner `config.xml` lauscht, und der aus den Optionen, auf
/// den [`Instance::listen_on`] gleich danach wechseln kann.
fn listen_ports(config: &str, wanted: &str) -> Vec<u16> {
    config
        .split("<listenAddress>")
        .skip(1)
        .filter_map(|rest| Some(rest.split_once('<')?.0))
        .chain([wanted])
        .filter_map(|address| address.rsplit_once(':')?.1.parse().ok())
        .collect()
}

fn random_key() -> String {
    rand::rng()
        .sample_iter(&Alphanumeric)
        .take(32)
        .map(char::from)
        .collect()
}

#[cfg(test)]
#[path = "process_tests.rs"]
mod tests;
