//! The hub Syncthing: started by the Zentrale and kept at its desired state with the same
//! reconciler the agents use.

use std::time::Duration;

use stellwerk_engine::Client;
use stellwerk_engine::monitor::{self, Snapshot};
use stellwerk_protocol::messages::ApplyError;
use stellwerk_protocol::status::RemoteChange;
use tokio::sync::{mpsc, watch};

use crate::activity::readable;
use crate::app::App;
use crate::hub_troubles::{Troubles, with_usable_ids};
use crate::live::{Counted, summarize_changes};
use crate::model::Config;
use crate::webhook::{self, Event};
use crate::{desired, phones, store};

/// Changes arriving at the hub are collected this long before one activity entry per device
/// and folder is written ("laptop changed 18 files in Projekte").
pub const ACTIVITY_WINDOW: Duration = Duration::from_secs(30);

/// From this many files deleted within one window on, someone is told.
const MASS_DELETION: usize = 100;

/// The first retry after a failed hub reconcile; each further one waits twice as long.
const FIRST_RETRY: Duration = Duration::from_secs(1);
const MAX_RETRY: Duration = Duration::from_secs(60);

/// Reconciles the hub now and after every new revision, until the app goes away. A failed
/// reconcile is retried with a growing delay, so a device added while the hub was briefly
/// unreachable still becomes its peer.
pub async fn run(app: App, client: Client) {
    let mut revisions = app.revisions();
    let mut retry = None;
    let mut troubles = Troubles::default();
    loop {
        revisions.borrow_and_update();
        retry = next_retry(retry, reconcile(&app, &client, &mut troubles).await);
        let changed = match retry {
            None => revisions.changed().await,
            Some(delay) => tokio::select! {
                changed = revisions.changed() => changed,
                () = tokio::time::sleep(delay) => Ok(()),
            },
        };
        if changed.is_err() {
            return;
        }
    }
}

/// How long to wait before trying again: nothing after a success, otherwise doubling from
/// [`FIRST_RETRY`] up to [`MAX_RETRY`].
fn next_retry(previous: Option<Duration>, succeeded: bool) -> Option<Duration> {
    if succeeded {
        return None;
    }
    Some(previous.map_or(FIRST_RETRY, |delay| (delay * 2).min(MAX_RETRY)))
}

/// Brings the hub to its desired state; `false` when anything failed. A device whose Syncthing ID
/// is unusable is left out, so that it does not hold up the others.
async fn reconcile(app: &App, client: &Client, troubles: &mut Troubles) -> bool {
    let config = match app.store().config().await {
        Ok(config) => config,
        Err(err) => {
            tracing::error!(%err, "could not read the configuration");
            return false;
        }
    };
    let (config, notices) = with_usable_ids(config);
    troubles.devices(app, &notices).await;
    let state = desired::for_hub(&config, app.hub());
    match stellwerk_engine::reconcile(client, &state).await {
        Ok(outcome) => {
            for failure in &outcome.failures {
                tracing::error!(call = ?failure.call, error = %failure.error, "hub refused a change");
            }
            tracing::debug!(
                revision = state.revision,
                calls = outcome.calls.len(),
                "hub reconciled"
            );
            let errors: Vec<ApplyError> = outcome
                .failures
                .iter()
                .map(|failure| ApplyError {
                    folder: failure.call.folder().map(str::to_string),
                    // Der Ordner und seine Muster scheitern oft am selben Grund: ein Eintrag.
                    message: readable(&failure.error.to_string()).to_string(),
                })
                .collect();
            troubles.hub(app, &errors, &config.folders).await;
            // Also after errors: a folder the hub keeps refusing has nothing to do with it.
            turn_away(app, client, &config).await;
            errors.is_empty()
        }
        Err(err) => {
            tracing::error!(%err, "could not reconcile the hub");
            let error = ApplyError {
                folder: None,
                message: err.to_string(),
            };
            troubles.hub(app, &[error], &config.folders).await;
            false
        }
    }
}

/// Lets the hub turn away the computers removed since the last time ([`App::turn_away`]). Only here,
/// between two reconciles: it writes the whole configuration of the hub. One that `config` still or
/// again holds, or that did not work out, waits for the next time.
async fn turn_away(app: &App, client: &Client, config: &Config) {
    for id in app.take_turned_away() {
        if config.devices.iter().any(|d| d.syncthing_id == id) {
            app.turn_away(&id);
        } else if let Err(err) = client.ignore_device(&id).await {
            tracing::warn!(%err, device = %id, "the hub still lists a removed device as knocking");
            app.turn_away(&id);
        }
    }
}

/// Follows the hub's Syncthing: its folder states, every device's completion and connection go
/// into the live state; changes that arrive from devices and phones coming and going into the
/// activity feed.
pub async fn watch(app: App, client: Client, activity_window: Duration) {
    let (snapshots, mut latest) = watch::channel(Snapshot::default());
    let (changes, arrived) = mpsc::unbounded_channel();
    let monitor = tokio::spawn(monitor::run(
        client,
        monitor::Options { completion: true },
        snapshots,
        Some(changes),
    ));
    let activity = tokio::spawn(record_activity(app.clone(), arrived, activity_window));
    while latest.changed().await.is_ok() {
        let snapshot = latest.borrow_and_update().clone();
        let before = app.live().hub.connections;
        let after = snapshot.connections.clone();
        app.set_hub_snapshot(snapshot);
        if before == after {
            continue;
        }
        if let Ok(config) = app.store().config().await {
            let changes = phones::connection_changes(&config, &before, &after);
            phones::record_connections(&app, &changes).await;
        }
    }
    monitor.abort();
    activity.abort();
}

async fn record_activity(
    app: App,
    mut arrived: mpsc::UnboundedReceiver<Vec<RemoteChange>>,
    window: Duration,
) {
    while let Some(first) = arrived.recv().await {
        let mut batch = first;
        let window = tokio::time::sleep(window);
        tokio::pin!(window);
        loop {
            tokio::select! {
                () = &mut window => break,
                more = arrived.recv() => match more {
                    Some(more) => batch.extend(more),
                    None => break,
                },
            }
        }
        let Ok(config) = app.store().config().await else {
            continue;
        };
        let at = store::now();
        for (device, folder, count) in summarize_changes(&config, &batch) {
            record_counted(&app, at, &device, &folder, count).await;
        }
        app.tick();
    }
}

/// Changes and deletions as an entry each; many deletions also go to the webhook.
async fn record_counted(app: &App, at: i64, device: &str, folder: &str, count: Counted) {
    for (kind, files) in [("changes", count.changed), ("deletions", count.deleted)] {
        if files > 0 {
            let _ = app
                .store()
                .add_event(at, Some(device), Some(folder), kind, &files.to_string())
                .await;
        }
    }
    if is_mass_deletion(count) {
        let files = count.deleted.to_string();
        webhook::notify(app, Event::Deleted, Some(device), Some(folder), &files).await;
    }
}

/// Many files gone at once, perhaps by mistake. A renamed directory counts as as many deleted as
/// new files and is none, nor is one with a few files deleted besides.
fn is_mass_deletion(count: Counted) -> bool {
    count.deleted >= MASS_DELETION
        && (count.deleted >= count.changed + MASS_DELETION || count.deleted > 2 * count.changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn many_deleted_files_stand_out_but_not_a_renamed_directory() {
        let count = |changed, deleted| Counted { changed, deleted };
        assert!(is_mass_deletion(count(3, 100)));
        assert!(!is_mass_deletion(count(0, 99)));
        assert!(!is_mass_deletion(count(500, 500)), "a renamed directory");
        assert!(!is_mass_deletion(count(500, 501)), "and one file deleted");
        assert!(is_mass_deletion(count(500, 600)), "and many files deleted");
    }

    #[test]
    fn failures_are_retried_with_a_growing_delay_until_one_succeeds() {
        let first = next_retry(None, false);
        assert_eq!(first, Some(FIRST_RETRY));
        assert_eq!(next_retry(first, false), Some(FIRST_RETRY * 2));
        assert_eq!(next_retry(Some(MAX_RETRY), false), Some(MAX_RETRY));
        assert_eq!(next_retry(Some(MAX_RETRY), true), None);
        assert_eq!(next_retry(None, true), None);
    }
}
