//! Die Probezeit einer neuen Version nach dem Selbst-Update: Startet sie immer wieder und fällt
//! aus, bevor der Server sie einlässt, kommt die vorige Version zurück, die bis dahin daneben
//! liegt. Der alte Agent schreibt vor dem Tausch auf, was er tut ([`expect`]); der neue zählt
//! seine Starts.
//!
//! Gezählt werden nur Ausfälle. Ein Agent, der läuft und den Server nicht erreicht, ist nicht
//! ausgefallen, und einer, der gestoppt wird, auch nicht. Bringt die neue Version ein anderes
//! Syncthing mit, gibt es keinen Weg zurück: Das ältere lehnt eine Konfiguration des neueren ab
//! (lib/syncthing/utils.go, `LoadConfigAtStartup`), und dessen Datenbank kennt es nicht. Nach
//! einem Rückfall aktualisiert sich der Agent erst wieder, wenn es jemand in der Oberfläche
//! verlangt; eine Schleife kann nicht entstehen.

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::Context;
use serde::{Deserialize, Serialize};
use stellwerk_engine::pin::SYNCTHING_VERSION;
use tokio::sync::watch;

use crate::status::{Link, Status};
use crate::update;

const FILE: &str = "update.json";

/// So oft darf die neue Version ausfallen.
const FAILED_STARTS: u32 = 5;

/// Wie lange die neue Version durchhalten muss; die Tests nehmen kürzere Zeiten.
#[derive(Debug, Clone, Copy)]
pub struct Times {
    /// Läuft der Agent so lange, zählen die Ausfälle davor nicht mehr: Er kommt nur nicht zum
    /// Server.
    pub standing: Duration,
    /// So lange nach dem Einlass muss er noch laufen: Dann hat er auch den Soll-Zustand gesehen.
    pub after_welcome: Duration,
}

pub const TIMES: Times = Times {
    standing: Duration::from_secs(300),
    after_welcome: Duration::from_secs(60),
};

/// Ein Update, das sich noch bewähren muss.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Record {
    from: String,
    to: String,
    /// Die Syncthing-Version von `from`.
    syncthing: String,
    /// Starts von `to`, seit es zuletzt lief.
    starts: u32,
    /// Die Probezeit von `from`, falls sie noch lief: Scheitert dieses Update, geht sie weiter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    before: Option<Box<Record>>,
}

/// Welcher Agent hier läuft; für die Tests von außen gegeben.
#[derive(Debug, Clone)]
pub struct Me {
    pub exe: PathBuf,
    pub version: String,
    pub syncthing: String,
}

impl Me {
    pub fn current() -> anyhow::Result<Self> {
        Ok(Self {
            exe: update::current_exe()?,
            version: env!("CARGO_PKG_VERSION").into(),
            syncthing: SYNCTHING_VERSION.into(),
        })
    }
}

/// Die laufende Version auf Probe.
#[derive(Debug, Clone)]
pub struct Trial {
    data_dir: PathBuf,
    me: Me,
    times: Times,
}

fn path(data_dir: &Path) -> PathBuf {
    data_dir.join(FILE)
}

fn load(data_dir: &Path) -> Option<Record> {
    let text = std::fs::read_to_string(path(data_dir)).ok()?;
    serde_json::from_str(&text).ok()
}

fn save(data_dir: &Path, record: &Record) -> anyhow::Result<()> {
    let path = path(data_dir);
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_string(record)?)
        .and_then(|()| std::fs::rename(&tmp, &path))
        .with_context(|| format!("writing {}", path.display()))
}

/// Vor dem Tausch: `me` macht `version` Platz.
pub fn expect(data_dir: &Path, me: &Me, version: &str) -> anyhow::Result<()> {
    let before = load(data_dir)
        .filter(|record| record.to == me.version)
        .map(|record| {
            Box::new(Record {
                before: None,
                ..record
            })
        });
    let record = Record {
        from: me.version.clone(),
        to: version.into(),
        syncthing: me.syncthing.clone(),
        starts: 0,
        before,
    };
    save(data_dir, &record)
}

/// Der Tausch fiel aus: Es gilt wieder, was vor [`expect`] galt.
pub fn withdraw(data_dir: &Path) {
    match load(data_dir).and_then(|record| record.before) {
        Some(before) => {
            if let Err(err) = save(data_dir, &before) {
                tracing::warn!("cannot restore the trial of {}: {err:#}", before.to);
            }
        }
        None => forget(data_dir),
    }
}

fn forget(data_dir: &Path) {
    let _ = std::fs::remove_file(path(data_dir));
}

/// Beim Start: Nach zu vielen Ausfällen liegt danach die vorige Version an ihrem Platz, und der
/// Fehler lässt den Dienst sie starten. `None`: `me` ist nicht auf Probe.
pub fn begin(data_dir: &Path, me: Me, times: Times) -> anyhow::Result<Option<Trial>> {
    let Some(record) = load(data_dir) else {
        update::clean_up(&me.exe);
        return Ok(None);
    };
    if record.from == me.version {
        tracing::warn!(
            "the update to {} failed; {} runs again",
            record.to,
            me.version
        );
    }
    let own = if record.to == me.version {
        Some(record)
    } else {
        record.before.map(|before| *before)
    };
    let Some(mut record) = own.filter(|record| record.to == me.version) else {
        forget(data_dir);
        update::remove_previous(&me.exe);
        return Ok(None);
    };
    if record.starts >= FAILED_STARTS {
        let (to, from) = (&record.to, &record.from);
        if record.syncthing != me.syncthing {
            tracing::warn!(
                "{to} failed {} times in a row; {from} cannot come back, as its Syncthing does not read the data of the newer one",
                record.starts
            );
        } else {
            match update::go_back(&me.exe) {
                Ok(()) => {
                    anyhow::bail!(
                        "{to} failed {} times in a row; back to {from}",
                        record.starts
                    )
                }
                Err(err) => tracing::warn!("{to} keeps failing, and {from} is gone: {err:#}"),
            }
        }
    }
    record.starts = record.starts.saturating_add(1);
    if let Err(err) = save(data_dir, &record) {
        tracing::warn!("cannot count the starts after the update: {err:#}");
    }
    let data_dir = data_dir.to_path_buf();
    Ok(Some(Trial {
        data_dir,
        me,
        times,
    }))
}

impl Trial {
    /// Läuft neben dem Agenten, sobald sein Syncthing antwortet: Hält er durch, ist die Probezeit
    /// zurückgesetzt, und nach dem Einlass durch den Server bestanden.
    pub async fn watch(self, mut status: watch::Receiver<Status>) {
        let welcome = async {
            // Scheitert nur, wenn der Agent endet, und dann endet auch diese Aufgabe.
            let _ = status.wait_for(|s| s.link == Link::Connected).await;
            tokio::time::sleep(self.times.after_welcome).await;
        };
        tokio::pin!(welcome);
        tokio::select! {
            () = &mut welcome => {}
            () = tokio::time::sleep(self.times.standing) => {
                self.recount(|_| 0);
                welcome.await;
            }
        }
        self.pass();
    }

    /// Der Agent wurde gestoppt; dieser Start war kein Ausfall.
    pub fn stopped(&self) {
        self.recount(|starts| starts.saturating_sub(1));
    }

    fn recount(&self, count: impl FnOnce(u32) -> u32) {
        if let Some(mut record) = self.record() {
            record.starts = count(record.starts);
            if let Err(err) = save(&self.data_dir, &record) {
                tracing::warn!("cannot count the starts after the update: {err:#}");
            }
        }
    }

    fn pass(&self) {
        if self.record().is_some() {
            tracing::info!("the update to {} works", self.me.version);
            forget(&self.data_dir);
            update::remove_previous(&self.me.exe);
        }
    }

    /// Nur der eigene Eintrag: Inzwischen kann das nächste Update begonnen haben.
    fn record(&self) -> Option<Record> {
        load(&self.data_dir).filter(|record| record.to == self.me.version)
    }
}

#[cfg(test)]
#[path = "trial_tests.rs"]
mod tests;
