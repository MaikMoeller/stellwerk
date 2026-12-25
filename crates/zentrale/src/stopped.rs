//! Ordner, die Syncthing auf dem Server oder einem Gerät angehalten hat: ein Laufwerk, das nicht
//! eingehängt ist, ein fehlendes Verzeichnis. Von selbst geht es dort nicht weiter, deshalb kommt
//! es in den Verlauf und an den Webhook, nicht nur in die Oberfläche.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use stellwerk_engine::monitor::NOT_STARTED;
use stellwerk_protocol::status::{FolderStatus, SyncState};

use crate::activity::{MAX_ONE_BY_ONE, readable};
use crate::app::App;
use crate::live::Live;
use crate::model::Config;
use crate::store::events::shortened;
use crate::store::{self, now};
use crate::webhook::{self, Event};

/// Wie oft nachgesehen wird.
pub const CHECK_EVERY: Duration = Duration::from_secs(60);

/// Die ID des Geräts, `None` für den Server.
type Place = Option<String>;

/// Die angehaltenen Ordner je Ort: Ordner-ID und warum.
type Stopped = BTreeMap<Place, BTreeMap<String, String>>;

/// Was gemeldet ist, von einem [`check`] zum nächsten.
#[derive(Debug, Default)]
pub struct Told {
    /// Was beim letzten Nachsehen stand.
    before: Stopped,
    told: BTreeSet<(Place, String)>,
}

impl Told {
    /// Was jetzt zu melden ist: was schon beim letzten Mal stand und noch nicht gemeldet ist. Ein
    /// Laufwerk, das nach dem Einschalten etwas später kommt, meldet so nichts. Läuft ein Ordner
    /// wieder, wird sein nächster Halt erneut gemeldet; ein Gerät, das nicht in `online` ist, sagt
    /// darüber nichts.
    fn next(&mut self, stopped: Stopped, online: &BTreeSet<String>) -> Stopped {
        let stands = |list: &Stopped, place: &Place, folder: &str| {
            list.get(place).is_some_and(|at| at.contains_key(folder))
        };
        self.told.retain(|(place, folder)| {
            let away = place.as_ref().is_some_and(|id| !online.contains(id));
            away || stands(&stopped, place, folder)
        });
        let mut new = stopped.clone();
        new.retain(|place, folders| {
            folders.retain(|folder, _| {
                stands(&self.before, place, folder)
                    && self.told.insert((place.clone(), folder.clone()))
            });
            !folders.is_empty()
        });
        self.before = stopped;
        new
    }
}

/// Alle angehaltenen Ordner auf dem Server und den verbundenen Geräten.
fn stopped(config: &Config, live: &Live, online: &BTreeSet<String>) -> Stopped {
    let on_devices = config
        .devices
        .iter()
        .filter(|device| device.approved && online.contains(&device.id))
        .filter_map(|device| {
            let held = |folder: &str| {
                let mut shares = config.shares.iter();
                shares.any(|s| s.device_id == device.id && s.folder_id == folder)
            };
            let reported = &live.devices.get(&device.id)?.folders;
            let mut folders = stopped_of(config, reported, &held);
            // Warum ein neuer Ordner noch wartet, ging schon als Fehler beim Anwenden an den Webhook;
            // vom Server selbst steht der nur im Verlauf.
            folders.retain(|_, why| why != NOT_STARTED);
            Some((Some(device.id.clone()), folders))
        });
    [(None, stopped_of(config, &live.hub.folders, &|_| true))]
        .into_iter()
        .chain(on_devices)
        .filter(|(_, folders)| !folders.is_empty())
        .collect()
}

fn stopped_of(
    config: &Config,
    reported: &[FolderStatus],
    held: &impl Fn(&str) -> bool,
) -> BTreeMap<String, String> {
    reported
        .iter()
        .filter(|status| status.error.is_some() || status.state == SyncState::Error)
        .filter_map(|status| {
            let mut folders = config.folders.iter();
            let folder = folders.find(|f| f.syncthing_folder_id == status.folder)?;
            let why = status
                .error
                .as_deref()
                .unwrap_or("Syncthing stopped the folder");
            held(&folder.id).then(|| (folder.id.clone(), shortened(readable(why)).into_owned()))
        })
        .collect()
}

/// Sieht immer nach `every` nach, bis die Aufgabe abgebrochen wird. Gemeldetes steht nur im
/// Speicher: Was nach einem Neustart noch steht, wird noch einmal gemeldet.
pub async fn watch(app: App, every: Duration) {
    let mut told = Told::default();
    loop {
        tokio::time::sleep(every).await;
        if let Err(err) = check(&app, &mut told).await {
            tracing::warn!(%err, "could not look for stopped folders");
        }
    }
}

/// Sieht einmal nach und meldet, was schon beim vorigen Mal stand.
pub async fn check(app: &App, told: &mut Told) -> store::Result<()> {
    let config = app.store().config().await?;
    let online = app.online_everywhere(&config).into_keys().collect();
    let new = told.next(stopped(&config, &app.live(), &online), &online);
    for (place, folders) in &new {
        tell(app, place.as_deref(), folders).await;
    }
    if !new.is_empty() {
        app.tick();
    }
    Ok(())
}

/// Viele auf einmal, etwa alle Ordner eines Laufwerks, sind eine Meldung.
async fn tell(app: &App, device: Option<&str>, folders: &BTreeMap<String, String>) {
    let entries: Vec<(Option<&str>, String)> = match folders.values().next() {
        Some(why) if folders.len() > MAX_ONE_BY_ONE => {
            vec![(None, format!("{} folders stopped: {why}", folders.len()))]
        }
        _ => folders
            .iter()
            .map(|(folder, why)| (Some(folder.as_str()), why.clone()))
            .collect(),
    };
    let kind = device.map_or("hub_error", |_| "error");
    for (folder, text) in entries {
        let store = app.store();
        if let Err(err) = store.add_event(now(), device, folder, kind, &text).await {
            tracing::warn!(%err, "could not log a stopped folder");
        }
        webhook::notify(app, Event::Error, device, folder, &text).await;
    }
}
