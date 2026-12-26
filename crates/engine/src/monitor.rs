//! Watching a running Syncthing: folder summaries, how far other devices are, and changes that
//! arrive from them. Long-polls `/rest/events` and, at most once per [`THROTTLE`], reads what the
//! events name afresh: counting what a device lacks is costly for Syncthing in a large folder.

use std::time::Duration;

use serde::Deserialize;
use stellwerk_protocol::status::{Completion, FolderStatus, RemoteChange, SyncState};
use tokio::sync::{mpsc, watch};
use tokio::time::Instant;

use crate::client::Client;
use crate::error::{Error, Result, without_included_lines};
use crate::peers::{PeerConnection, PendingDevice, share_state};
use crate::syncthing_config::FolderConfig;
use scope::Scope;

/// At most one fresh read per second, as the plan's status messages need.
pub const THROTTLE: Duration = Duration::from_secs(1);
/// Read everything again after about this long, whatever the events say.
const FULL_REFRESH: Duration = Duration::from_secs(30);
/// How long to wait for events at most.
const EVENTS_WAIT_SECS: u32 = 30;
const RETRY: Duration = Duration::from_secs(5);
/// Failed reads in a row before the monitor warns: one can fail while a folder is removed.
const FAILURES_TO_WARN: u32 = 3;

/// The events that change what a snapshot shows (lib/events/events.go).
const EVENTS: &str = "StateChanged,FolderSummary,FolderErrors,FolderCompletion,FolderWatchStateChanged,\
                      LocalIndexUpdated,RemoteIndexUpdated,DeviceConnected,\
                      DeviceDisconnected,ConfigSaved,PendingDevicesChanged,\
                      ClusterConfigReceived";
const REMOTE_CHANGE: &str = "RemoteChangeDetected";

/// Everything the monitor knows at one moment.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snapshot {
    pub folders: Vec<FolderStatus>,
    /// Only with [`Options::completion`]: every folder × every other device in it.
    pub completion: Vec<Completion>,
    /// Only with [`Options::completion`]: every configured device, connected or not.
    pub connections: Vec<PeerConnection>,
    /// Only with [`Options::completion`]: devices that knocked without being configured.
    pub pending: Vec<PendingDevice>,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Options {
    /// Also read how far every other device is, who is connected and who knocked (the hub
    /// does, agents do not).
    pub completion: bool,
}

/// `GET /rest/db/status`, the part that is used (lib/model/folder_summary.go).
#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct FolderSummary {
    pub state: String,
    pub error: String,
    pub watch_error: String,
    pub errors: u64,
    pub global_files: u64,
    pub global_bytes: u64,
    pub need_files: u64,
    pub need_bytes: u64,
    pub need_deletes: u64,
    pub need_total_items: u64,
    pub receive_only_total_items: u64,
    pub receive_only_changed_deletes: u64,
    pub local_total_items: u64,
    pub global_total_items: u64,
    /// The number of the last local change in the index; 0 for a folder Syncthing has not
    /// scanned a file of yet.
    pub sequence: u64,
}

/// `GET /rest/db/completion` (lib/model/model.go, `FolderCompletion.Map`).
#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct CompletionReply {
    pub completion: f64,
    pub need_bytes: u64,
    pub need_items: u64,
    /// `valid`, `notSharing`, `paused` or `unknown` (lib/model/folderstate.go).
    pub remote_state: String,
    /// The highest index sequence known from the device; above 0 once it announced the folder.
    pub sequence: i64,
}

/// One entry of `GET /rest/events`.
#[derive(Debug, Clone, Deserialize)]
pub struct Event {
    pub id: u64,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub data: serde_json::Value,
}

/// Syncthing's folder state names (lib/model/folderstate.go) in the protocol's terms.
pub fn sync_state(state: &str) -> SyncState {
    match state {
        "idle" => SyncState::Idle,
        "scanning" => SyncState::Scanning,
        "syncing" | "sync-preparing" | "cleaning" => SyncState::Syncing,
        "scan-waiting" | "sync-waiting" | "clean-waiting" => SyncState::Waiting,
        "error" => SyncState::Error,
        _ => SyncState::Unknown,
    }
}

/// The local changes other devices count as missing. Syncthing reports no count of items only
/// this device has, but they are what the local total holds beyond the global one, once what it
/// lacks (still to fetch, deleted here) and what it still has to delete are taken into account.
fn local_changes_on_hub(summary: &FolderSummary, need_items: u64) -> u64 {
    let added = (summary.local_total_items + need_items + summary.receive_only_changed_deletes)
        .saturating_sub(summary.global_total_items + summary.need_deletes);
    summary.receive_only_total_items.saturating_sub(added)
}

/// How a watch error ends when a directory vanished while Syncthing set the watching up. It tries
/// again by itself, first after a minute (lib/model/folder.go, `monitorWatch`), and nobody can help.
const VANISHED: &str = "no such file or directory";

pub fn folder_status(folder: &str, summary: &FolderSummary) -> FolderStatus {
    let need_items = summary
        .need_total_items
        .saturating_sub(summary.need_deletes);
    let some = |text: &String| (!text.is_empty()).then(|| text.clone());
    FolderStatus {
        folder: folder.to_string(),
        state: sync_state(&summary.state),
        global_files: summary.global_files,
        global_bytes: summary.global_bytes,
        need_files: summary.need_files,
        need_bytes: summary.need_bytes,
        need_items: Some(need_items),
        local_changes: Some(summary.receive_only_total_items),
        local_changes_on_hub: Some(local_changes_on_hub(summary, need_items)),
        errors: summary.errors,
        error: some(&without_included_lines(&summary.error).into_owned()),
        watch_error: some(&summary.watch_error).filter(|text| !text.ends_with(VANISHED)),
    }
}

/// Für einen Ordner, der noch auf seine Ausschlüsse wartet ([`crate::reconcile::plan`]), meldet
/// Syncthing nichts (lib/model/folder_summary.go, `Summary`). Bleibt er stehen, soll es auffallen.
pub const NOT_STARTED: &str = "the folder has not started: its ignore patterns could not be set yet, \
                           the activity log says why";

/// `RemoteChangeDetected` events as changes; other events are skipped.
pub fn remote_changes(events: &[Event]) -> Vec<RemoteChange> {
    events
        .iter()
        .filter(|event| event.kind == REMOTE_CHANGE)
        .filter_map(|event| {
            let data = &event.data;
            Some(RemoteChange {
                folder: data.get("folder")?.as_str()?.to_string(),
                modified_by: data.get("modifiedBy")?.as_str()?.to_string(),
                path: data.get("path")?.as_str()?.to_string(),
                deleted: data.get("action").and_then(|a| a.as_str()) == Some("deleted"),
            })
        })
        .collect()
}

/// Reads the state of every configured folder, and with `completion` how far each other
/// device in it is.
pub async fn snapshot(client: &Client, options: Options) -> Result<Snapshot> {
    refresh(client, options, &Snapshot::default(), &Scope::All).await
}

/// `last` with everything in `scope` read afresh, and any folder it does not know yet.
async fn refresh(
    client: &Client,
    options: Options,
    last: &Snapshot,
    scope: &Scope,
) -> Result<Snapshot> {
    let config = client.config().await?;
    let mut snapshot = Snapshot::default();
    let my_id = if options.completion {
        snapshot.connections = client.connections().await?;
        snapshot.pending = client.pending_devices().await?;
        client.my_id().await?
    } else {
        String::new()
    };
    for folder in &config.folders {
        let known = last.folders.iter().find(|f| f.folder == folder.id);
        let known = known.filter(|_| !scope.has_folder(&folder.id));
        snapshot.folders.push(match known {
            Some(known) => known.clone(),
            None => {
                let summary = client.folder_summary(&folder.id).await?;
                let mut status = folder_status(&folder.id, &summary);
                if folder.paused {
                    (status.state, status.error) = (SyncState::Error, Some(NOT_STARTED.into()));
                }
                status
            }
        });
        if options.completion {
            let kept: Vec<&Completion> = last
                .completion
                .iter()
                .filter(|c| {
                    known.is_some() && c.folder == folder.id && !scope.has_device(&c.device)
                })
                .collect();
            let read = completion(client, folder, &my_id, &snapshot.connections, &kept).await?;
            snapshot.completion.extend(read);
        }
    }
    Ok(snapshot)
}

/// How far every other device in `folder` is; those in `kept` are not asked for again.
async fn completion(
    client: &Client,
    folder: &FolderConfig,
    my_id: &str,
    connections: &[PeerConnection],
    kept: &[&Completion],
) -> Result<Vec<Completion>> {
    let mut read = Vec::new();
    for device in folder.devices.iter().filter(|d| d.device_id != my_id) {
        if let Some(known) = kept.iter().find(|c| c.device == device.device_id) {
            read.push((*known).clone());
            continue;
        }
        let reply = client.completion(&folder.id, &device.device_id).await?;
        let connected = connections
            .iter()
            .any(|c| c.device == device.device_id && c.connected);
        read.push(Completion {
            folder: folder.id.clone(),
            device: device.device_id.clone(),
            percent: reply.completion,
            need_bytes: reply.need_bytes,
            need_items: reply.need_items,
            share: share_state(&reply.remote_state, reply.sequence, connected),
        });
    }
    Ok(read)
}

/// Runs until the receivers are gone: publishes a new snapshot whenever it changed and sends
/// arriving remote changes to `changes`. Syncthing keeps events for a mask only from its first
/// request on, so start this together with Syncthing.
pub async fn run(
    client: Client,
    options: Options,
    snapshots: watch::Sender<Snapshot>,
    changes: Option<mpsc::UnboundedSender<Vec<RemoteChange>>>,
) {
    let forward = async {
        if let Some(changes) = &changes {
            forward_changes(&client, changes).await;
        }
        std::future::pending::<()>().await;
    };
    tokio::select! {
        () = follow(&client, options, &snapshots) => {}
        () = forward => {}
    }
}

/// Passes remote changes on as they arrive. Their own mask and no pause: Syncthing keeps only the
/// last 1000 events of a mask (lib/api/api.go, `EventSubBufferSize`), and a large sync brings more
/// than that while a snapshot is read.
async fn forward_changes(client: &Client, changes: &mpsc::UnboundedSender<Vec<RemoteChange>>) {
    let mut since = 0;
    while !changes.is_closed() {
        match client.events(since, REMOTE_CHANGE, EVENTS_WAIT_SECS).await {
            Ok(events) => {
                since = events.last().map_or(since, |event| event.id);
                let arrived = remote_changes(&events);
                if !arrived.is_empty() {
                    let _ = changes.send(arrived);
                }
            }
            Err(err) => {
                tracing::debug!(%err, "stream of remote changes interrupted");
                tokio::time::sleep(RETRY).await;
            }
        }
    }
}

/// Keeps `snapshots` up to date until nobody listens. The IDs of a mask's events count up by one, so
/// a gap means that Syncthing dropped some: then everything is read.
async fn follow(client: &Client, options: Options, snapshots: &watch::Sender<Snapshot>) {
    // Syncthing keeps events of a mask from its first request on (lib/api/api.go, `getEventSub`):
    // ask once before the first read, or a change during it is lost.
    let mut since = match client.events(0, EVENTS, 0).await {
        Ok(events) => events.last().map_or(0, |event| event.id),
        Err(_) => 0,
    };
    let mut failures = 0_u32;
    let mut scope = Scope::All;
    let mut full_at = Instant::now();
    loop {
        if full_at.elapsed() >= FULL_REFRESH {
            scope = Scope::All;
        }
        let last = snapshots.borrow().clone();
        let read = refresh(client, options, &last, &scope).await;
        note_failures(&mut failures, read.as_ref().err());
        // What a failed read was for is read with everything else the next time.
        let complete = read.is_ok();
        if let Ok(fresh) = read {
            if scope == Scope::All {
                // From its end on: a read that takes longer than that still gets a pause after it.
                full_at = Instant::now();
            }
            snapshots.send_if_modified(|current| {
                let modified = *current != fresh;
                *current = fresh;
                modified
            });
        }
        if snapshots.is_closed() {
            return;
        }
        let wait = if complete {
            wait_secs(full_at)
        } else {
            EVENTS_WAIT_SECS
        };
        match client.events(since, EVENTS, wait).await {
            Ok(events) => {
                let gapless =
                    !events.is_empty() && events.iter().zip(since + 1..).all(|(e, id)| e.id == id);
                since = events.last().map_or(since, |event| event.id);
                scope = if complete && gapless {
                    Scope::of(&events)
                } else {
                    Scope::All
                };
                tokio::time::sleep(THROTTLE).await;
            }
            Err(err) => {
                tracing::debug!(%err, "event stream interrupted");
                scope = Scope::All;
                tokio::time::sleep(RETRY).await;
            }
        }
    }
}

/// How long to wait for events, so that the next full read is not late.
fn wait_secs(full_at: Instant) -> u32 {
    let left = FULL_REFRESH.saturating_sub(full_at.elapsed()).as_secs();
    u32::try_from(left).unwrap_or(EVENTS_WAIT_SECS)
}

/// Counts failed reads in a row and warns once there are [`FAILURES_TO_WARN`].
fn note_failures(failures: &mut u32, err: Option<&Error>) {
    let Some(err) = err else {
        if *failures >= FAILURES_TO_WARN {
            tracing::info!("Syncthing answers again");
        }
        *failures = 0;
        return;
    };
    *failures += 1;
    if *failures == FAILURES_TO_WARN {
        tracing::warn!(%err, "Syncthing does not answer; has it exited?");
    } else {
        tracing::debug!(%err, "could not read Syncthing's state");
    }
}

mod scope;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod watching_tests;
