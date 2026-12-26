//! Eine Zentrale mit zwei Geräten, die sich stoppen, mit anderen Daten füllen und wieder starten
//! lässt.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use stellwerk_protocol::FolderMode;
use stellwerk_zentrale::server::{Options, Running, start};
use stellwerk_zentrale::store::{ShareChange, now};
use tempfile::TempDir;

use super::{Agent, options, pair_agent, start_agent, wait_for, wait_for_file};

/// Eine Zentrale mit den Geräten `a` und `b`, die beide `docs` abgleichen. Gestoppt, wenn ein Test
/// ihre Dateien ändert: Offene Sitzungen enden erst mit dem Prozess, hier also mit dem Agenten.
pub struct Setup {
    pub tmp: TempDir,
    pub options: Options,
    addr: std::net::SocketAddr,
    /// Syncthings Ordner-ID, zugleich der Name des Verzeichnisses auf dem Hub.
    pub folder: String,
    running: Option<(Running, [Agent; 2])>,
}

impl Setup {
    pub async fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let options = options(tmp.path()).await;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let zentrale = start(&options, listener).await.unwrap();
        let agents = [
            pair_agent(&zentrale, tmp.path().join("a")).await,
            pair_agent(&zentrale, tmp.path().join("b")).await,
        ];
        let mut setup = Self {
            addr: zentrale.addr,
            tmp,
            options,
            folder: String::new(),
            running: Some((zentrale, agents)),
        };
        setup.folder = setup.share("docs").await;
        setup
    }

    pub fn zentrale(&self) -> &Running {
        &self.running.as_ref().unwrap().0
    }

    /// Ein Ordner auf beiden Geräten, unter `<gerät>-<name>`.
    pub async fn share(&self, name: &str) -> String {
        let app = &self.zentrale().app;
        let devices = wait_for("both devices", || async {
            let devices = app.store().config().await.ok()?.devices;
            (devices.len() == 2).then_some(devices)
        })
        .await;
        let folder = app.store().create_folder(name, now()).await.unwrap();
        let shares: Vec<_> = devices
            .iter()
            .map(|device| ShareChange {
                folder_id: folder.id.clone(),
                device_id: device.id.clone(),
                mode: Some(FolderMode::SendReceive),
                path: Some(self.dir(&device.name, name).to_string_lossy().into_owned()),
            })
            .collect();
        app.store().apply_shares(&shares).await.unwrap();
        app.changed().await.unwrap();
        for device in ["a", "b"] {
            let marker = self.dir(device, name).join(".stfolder");
            wait_for("the folder on the device", || async {
                marker.exists().then_some(())
            })
            .await;
        }
        folder.syncthing_folder_id
    }

    pub fn dir(&self, device: &str, folder: &str) -> PathBuf {
        self.tmp.path().join(format!("{device}-{folder}"))
    }

    pub fn file(&self, device: &str, name: &str) -> PathBuf {
        self.dir(device, "docs").join(name)
    }

    pub fn data(&self) -> &Path {
        &self.options.data_dir
    }

    pub fn on_hub(&self, name: &str) -> PathBuf {
        self.data().join("folders").join(&self.folder).join(name)
    }

    /// Schreibt eine Datei auf `a` und wartet, bis sie über den Hub auf `b` ist.
    pub async fn write(&self, name: &str, contents: &str) {
        std::fs::write(self.file("a", name), contents).unwrap();
        wait_for_file(&self.on_hub(name), contents).await;
        wait_for_file(&self.file("b", name), contents).await;
    }

    pub async fn stop(&mut self) {
        let (zentrale, [a, b]) = self.running.take().unwrap();
        a.stop().await;
        b.stop().await;
        zentrale.stop().await.unwrap();
    }

    pub async fn try_start(&self) -> anyhow::Result<Running> {
        let listener = tokio::net::TcpListener::bind(self.addr).await.unwrap();
        start(&self.options, listener).await
    }

    pub async fn start(&mut self) {
        let zentrale = self.try_start().await.unwrap();
        let agents = [
            start_agent(self.tmp.path().join("a")).await,
            start_agent(self.tmp.path().join("b")).await,
        ];
        self.running = Some((zentrale, agents));
    }

    /// Schreibt auf dem Server statt auf einem Gerät und wartet auf beide Geräte.
    pub async fn write_on_hub(&self, name: &str, contents: &str) {
        std::fs::write(self.on_hub(name), contents).unwrap();
        let hub = self.zentrale().app.hub_client();
        hub.scan(&self.folder).await.unwrap();
        for device in ["a", "b"] {
            wait_for_file(&self.file(device, name), contents).await;
        }
    }

    /// Das Datenverzeichnis ist verloren; was darin war, liegt danach im zurückgegebenen.
    pub fn lose_data(&self) -> PathBuf {
        let lost = self.tmp.path().join("lost");
        std::fs::rename(self.data(), &lost).unwrap();
        lost
    }

    pub fn assert_on_devices(&self, files: &[(&str, &str)]) {
        for (name, contents) in files {
            for device in ["a", "b"] {
                let found = std::fs::read_to_string(self.file(device, name)).ok();
                assert_eq!(found.as_deref(), Some(*contents), "{name} on {device}");
            }
        }
    }
}

/// Wie `cp -a` und `tar` mit den Zeiten der Dateien: Haben Hub und Gerät verschiedene Stände, wird
/// der jüngere der gültige und der andere eine Konfliktkopie. Auf die Nanosekunde: Mit gerundeten
/// Zeiten hält Syncthing jede Datei für geändert (lib/protocol/bep_fileinfo.go, `ModTimeEqual`).
pub fn copy_all(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().map(Result::unwrap) {
        let to = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_all(&entry.path(), &to);
        } else {
            std::fs::copy(entry.path(), &to).unwrap();
            let modified = entry.metadata().unwrap().modified().unwrap();
            let copy = std::fs::File::options().write(true).open(&to).unwrap();
            copy.set_modified(modified).unwrap();
        }
    }
}

pub fn backup(data: &Path, target: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_stellwerk"))
        .arg("--data-dir")
        .arg(data)
        .arg("backup")
        .arg(target)
        .output()
        .unwrap()
}
