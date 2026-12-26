//! Shared state of a running Zentrale: the store, the hub, the current revision and who is
//! connected right now.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use tokio::sync::{Notify, watch};

use stellwerk_engine::Client;
use stellwerk_engine::files::Conflict;
use stellwerk_engine::monitor::Snapshot;
use stellwerk_protocol::messages::{ApplyError, Status};

use crate::arrivals::{Arrival, Arrivals};
use crate::browse::Jobs;
use crate::ca::Ca;
use crate::files::Conflicts;
use crate::folder_locks::FolderLocks;
use crate::live::{DeviceLive, Live};
use crate::model::{Config, Hub};
use crate::phones;
use crate::store::{NewDevice, Result, Store};
use crate::waiting::{Decision, Place, Refused, Waiting, WaitingView};
use crate::webhook::Webhook;

#[derive(Debug, Clone)]
pub struct App {
    inner: Arc<Inner>,
}

/// An agent's open socket: its number, since when, and where its folder picker requests go.
#[derive(Debug)]
struct Connection {
    number: u64,
    since: i64,
    jobs: Jobs,
}

#[derive(Debug)]
struct Inner {
    store: Store,
    hub: Hub,
    hub_client: Client,
    conflicts: Mutex<Conflicts>,
    /// Held during a search for conflicts, so that a slow one does not overwrite a newer one.
    conflict_search: tokio::sync::Mutex<()>,
    conflict_search_wanted: Notify,
    folder_locks: FolderLocks,
    revision: watch::Sender<u64>,
    /// Connected agents by device ID.
    online: Mutex<BTreeMap<String, Connection>>,
    connections: AtomicU64,
    live: Mutex<Live>,
    /// Raised on anything the UI shows live: revision, online states, folder states.
    ticks: watch::Sender<u64>,
    /// Whether agents without a code may wait for approval in the UI.
    lan_pairing: AtomicBool,
    waiting: Mutex<Waiting>,
    arrivals: Mutex<Arrivals>,
    /// Syncthing IDs of removed computers the hub has yet to turn away.
    turned_away: Mutex<BTreeSet<String>>,
    /// Falsche Anmeldungen in Folge; gesperrt, solange ein Passwort geprüft wird, damit die
    /// Prüfungen einzeln laufen.
    login_failures: Arc<tokio::sync::Mutex<u32>>,
    /// Gesperrt, solange eine falsche Anmeldung ihre Strafzeit wartet, damit die Strafzeiten
    /// nacheinander laufen.
    login_penalty: tokio::sync::Mutex<()>,
    /// The private CA devices are told to trust, set once at start.
    ca: OnceLock<Ca>,
    webhook: OnceLock<Webhook>,
}

impl App {
    pub async fn new(store: Store, hub: Hub, hub_client: Client) -> Result<Self> {
        let revision = store.revision().await?;
        Ok(Self {
            inner: Arc::new(Inner {
                store,
                hub,
                hub_client,
                conflicts: Mutex::default(),
                conflict_search: tokio::sync::Mutex::default(),
                conflict_search_wanted: Notify::new(),
                folder_locks: FolderLocks::default(),
                revision: watch::Sender::new(revision),
                online: Mutex::default(),
                connections: AtomicU64::new(0),
                live: Mutex::default(),
                ticks: watch::Sender::new(0),
                lan_pairing: AtomicBool::new(false),
                waiting: Mutex::default(),
                arrivals: Mutex::default(),
                turned_away: Mutex::default(),
                login_failures: Arc::default(),
                login_penalty: tokio::sync::Mutex::default(),
                ca: OnceLock::new(),
                webhook: OnceLock::new(),
            }),
        })
    }

    pub fn store(&self) -> &Store {
        &self.inner.store
    }

    pub fn hub(&self) -> &Hub {
        &self.inner.hub
    }

    /// The hub's Syncthing API.
    pub fn hub_client(&self) -> &Client {
        &self.inner.hub_client
    }

    /// Held while the files of a folder on the hub are changed.
    pub fn folder_locks(&self) -> &FolderLocks {
        &self.inner.folder_locks
    }

    pub fn conflicts(&self) -> BTreeMap<String, Vec<Conflict>> {
        lock(&self.inner.conflicts).found.clone()
    }

    /// Beginnt eine Suche nach Konflikten, sobald keine andere läuft; sie endet mit dem Guard.
    pub async fn begin_conflict_search(&self) -> tokio::sync::MutexGuard<'_, ()> {
        let search = self.inner.conflict_search.lock().await;
        lock(&self.inner.conflicts).resolved.clear();
        search
    }

    /// The result of a search, without what was resolved since it began.
    pub fn set_conflicts(&self, found: BTreeMap<String, Vec<Conflict>>) {
        self.change_conflicts(|conflicts| conflicts.found = found);
    }

    /// Takes a resolved conflict off the list and has the hub searched again soon: other copies
    /// of the same file may look different now.
    pub fn conflict_resolved(&self, folder_id: &str, path: &str) {
        let resolved = (folder_id.to_string(), path.to_string());
        self.change_conflicts(|conflicts| {
            conflicts.resolved.insert(resolved);
        });
        self.inner.conflict_search_wanted.notify_one();
    }

    /// Completes when [`Self::conflict_resolved`] asked for a search since the last time.
    pub async fn conflict_search_wanted(&self) {
        self.inner.conflict_search_wanted.notified().await;
    }

    fn change_conflicts(&self, change: impl FnOnce(&mut Conflicts)) {
        let changed = lock(&self.inner.conflicts).change(change);
        if changed {
            self.tick();
        }
    }

    /// Call after every change: agents and hub get the new desired state.
    pub async fn changed(&self) -> Result<()> {
        let revision = self.inner.store.revision().await?;
        self.inner
            .revision
            .send_if_modified(|reported| advance(reported, revision));
        self.tick();
        Ok(())
    }

    /// Falsche Anmeldungen in Folge. Sperren, solange ein Passwort geprüft wird.
    pub fn login_failures(&self) -> &Arc<tokio::sync::Mutex<u32>> {
        &self.inner.login_failures
    }

    /// Sperren, solange eine falsche Anmeldung ihre Strafzeit wartet.
    pub fn login_penalty(&self) -> &tokio::sync::Mutex<()> {
        &self.inner.login_penalty
    }

    /// Something the UI shows changed.
    pub fn tick(&self) {
        self.inner
            .ticks
            .send_modify(|tick| *tick = tick.wrapping_add(1));
    }

    /// Wakes up whenever the UI should refresh.
    pub fn ticks(&self) -> watch::Receiver<u64> {
        self.inner.ticks.subscribe()
    }

    pub fn set_device_status(&self, device_id: &str, status: Status, at: i64) {
        let Status {
            folders,
            can_update,
            can_explain,
        } = status;
        lock(&self.inner.live).devices.insert(
            device_id.to_string(),
            DeviceLive {
                at,
                folders,
                can_update,
                can_explain,
            },
        );
        self.tick();
    }

    /// What the device could not apply when it last tried; without any, it is up to date.
    pub fn set_apply_errors(&self, device_id: &str, errors: &[ApplyError]) {
        {
            let open = &mut lock(&self.inner.live).apply_errors;
            if errors.is_empty() {
                open.remove(device_id);
            } else {
                open.insert(device_id.to_string(), errors.to_vec());
            }
        }
        self.tick();
    }

    /// The hub should turn away the Syncthing of a computer that was removed: it runs on with its
    /// agent and would knock like a new phone. [`crate::hub`] does it with its next reconcile.
    pub fn turn_away(&self, syncthing_id: &str) {
        lock(&self.inner.turned_away).insert(syncthing_id.to_string());
    }

    /// Whom to turn away since the last time.
    pub fn take_turned_away(&self) -> BTreeSet<String> {
        std::mem::take(&mut lock(&self.inner.turned_away))
    }

    pub fn set_hub_snapshot(&self, snapshot: Snapshot) {
        lock(&self.inner.live).hub = snapshot;
        self.tick();
    }

    pub fn live(&self) -> Live {
        lock(&self.inner.live).clone()
    }

    /// Wakes up on every new revision.
    pub fn revisions(&self) -> watch::Receiver<u64> {
        self.inner.revision.subscribe()
    }

    /// Marks a device connected, with `jobs` for its folder picker, and returns the
    /// connection's number for [`Self::set_offline`].
    pub fn set_online(&self, device_id: &str, since: i64, jobs: Jobs) -> u64 {
        let number = self.inner.connections.fetch_add(1, Ordering::Relaxed);
        self.online().insert(
            device_id.to_string(),
            Connection {
                number,
                since,
                jobs,
            },
        );
        self.tick();
        number
    }

    /// Marks the device offline unless a newer connection of it took over meanwhile; returns
    /// whether it is offline now because of this.
    pub fn set_offline(&self, device_id: &str, connection: u64) -> bool {
        let removed = {
            let mut online = self.online();
            let current = online
                .get(device_id)
                .is_some_and(|c| c.number == connection);
            current && online.remove(device_id).is_some()
        };
        if removed {
            self.tick();
        }
        removed
    }

    /// Device ID → connected since, for the UI.
    pub fn online_devices(&self) -> BTreeMap<String, i64> {
        self.online()
            .iter()
            .map(|(id, connection)| (id.clone(), connection.since))
            .collect()
    }

    /// Device ID → connected since, for everything that shows who is online: agents by their
    /// socket, devices without an agent by the hub's connection to them.
    pub fn online_everywhere(&self, config: &Config) -> BTreeMap<String, i64> {
        let connections = lock(&self.inner.live).hub.connections.clone();
        let phones = config.devices.iter().filter_map(|device| {
            Some((
                device.id.clone(),
                phones::connected_since(device, &connections)?,
            ))
        });
        let mut online = self.online_devices();
        online.extend(phones);
        online
    }

    /// Where requests to a connected device's agent go; `None` while it is offline.
    pub(crate) fn jobs(&self, device_id: &str) -> Option<Jobs> {
        self.online().get(device_id).map(|c| c.jobs.clone())
    }

    pub fn ca(&self) -> Option<&Ca> {
        self.inner.ca.get()
    }

    /// Only the first call counts; the CA is set once at start.
    pub fn webhook(&self) -> Option<&Webhook> {
        self.inner.webhook.get()
    }

    pub fn set_webhook(&self, webhook: Webhook) {
        let _ = self.inner.webhook.set(webhook);
    }

    pub fn set_ca(&self, ca: Ca) {
        let _ = self.inner.ca.set(ca);
    }

    pub fn lan_pairing(&self) -> bool {
        self.inner.lan_pairing.load(Ordering::Relaxed)
    }

    pub fn set_lan_pairing(&self, on: bool) {
        self.inner.lan_pairing.store(on, Ordering::Relaxed);
    }

    /// Ein Platz für eine Verbindung, die noch kein gültiges Hello geschickt hat.
    pub fn arrive(&self) -> Arrival {
        lock(&self.inner.arrivals).join()
    }

    pub fn arrived(&self, ticket: u64) {
        lock(&self.inner.arrivals).leave(ticket);
    }

    /// Puts an agent without a code on the list for approval in the UI.
    pub fn wait_for_approval(&self, device: NewDevice, since: i64) -> Result<Place, Refused> {
        let place = lock(&self.inner.waiting).join(device, since)?;
        self.tick();
        Ok(place)
    }

    /// The agent disconnected while waiting.
    pub fn stop_waiting(&self, fingerprint: &str, ticket: u64) {
        if lock(&self.inner.waiting).leave(fingerprint, ticket) {
            self.tick();
        }
    }

    /// Takes a waiting agent off the list; see [`Waiting::decide`].
    pub fn decide_waiting(
        &self,
        fingerprint: &str,
        decision: Decision,
    ) -> Option<(NewDevice, tokio::sync::oneshot::Sender<Decision>)> {
        let taken = lock(&self.inner.waiting).decide(fingerprint, decision);
        if taken.is_some() {
            self.tick();
        }
        taken
    }

    pub fn waiting(&self) -> Vec<WaitingView> {
        lock(&self.inner.waiting).views()
    }

    fn online(&self) -> std::sync::MutexGuard<'_, BTreeMap<String, Connection>> {
        lock(&self.inner.online)
    }
}

/// A panic while holding a lock leaves plain data behind; keep using it.
fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Setzt die gemeldete Revision, aber nie zurück: Von zwei Änderungen, die sich überholen, kann die
/// spätere ihre schon gemeldet haben. Sagt, ob sie neu ist.
fn advance(reported: &mut u64, revision: u64) -> bool {
    let newer = revision > *reported;
    if newer {
        *reported = revision;
    }
    newer
}

#[cfg(test)]
mod tests {
    use super::advance;

    #[test]
    fn the_reported_revision_never_goes_back() {
        let mut reported = 78;
        assert!(advance(&mut reported, 80));
        assert!(!advance(&mut reported, 79), "overtaken by 80");
        assert_eq!(reported, 80);
        assert!(!advance(&mut reported, 80), "nothing new");
    }
}
