//! What is not in sync in a folder, for all its devices: the hub's `/rest/db/remoteneed` per
//! device, each online agent's own report ([`App::out_of_sync`], only to agents that can), and
//! what the hub needs, failed at or holds as conflict copies itself. Gathered once for a few
//! seconds ([`crate::unsynced::Cache`]), then answered a directory at a time.

use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use stellwerk_engine::out_of_sync::{facts, slashes};
use stellwerk_protocol::FolderMode;
use stellwerk_protocol::out_of_sync::MAX_FILES;
use stellwerk_protocol::status::ShareState;
use tokio::task::JoinSet;

use super::access::Reader;
use super::error::{ApiError, ApiResult};
use crate::app::App;
use crate::live::Live;
use crate::model::{Config, Device, Folder};
use crate::phones;
use crate::store::now;
use crate::unsynced::{
    self, ColumnFacts, ColumnView, Counts, DeviceWhy, DirView, Gathered, HubConflict, HubFacts,
    Request, ServerView, Upload,
};
use crate::why::{Author, Facts, HubMissing, Why, author_of, explain, version_of};

#[derive(Debug, Deserialize)]
pub struct UnsyncedQuery {
    dir: Option<String>,
    q: Option<String>,
    /// How many files of `dir` itself to list.
    files: Option<usize>,
}

/// The answer: the columns, the totals, and one directory of the tree.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct UnsyncedView<'a> {
    at: i64,
    columns: &'a [ColumnView],
    server: &'a ServerView,
    totals: Counts,
    truncated: bool,
    dir: DirView<'a>,
}

/// `GET /api/folders/{id}/unsynced?dir=&q=&files=`
pub async fn unsynced(
    State(app): State<App>,
    _: Reader,
    Path(folder_id): Path<String>,
    Query(query): Query<UnsyncedQuery>,
) -> ApiResult<Response> {
    let config = Arc::new(app.store().config().await?);
    let folder = config
        .folders
        .iter()
        .find(|f| f.id == folder_id)
        .cloned()
        .ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "folder not found"))?;
    let revision = *app.revisions().borrow();
    let gathered = app
        .unsynced()
        .get(&folder.id, revision, gather(&app, config, &folder))
        .await?;
    let request = Request {
        dir: query.dir.as_deref().unwrap_or_default(),
        search: query.q.as_deref().unwrap_or_default(),
        files: query
            .files
            .unwrap_or(unsynced::tree::PAGE)
            .clamp(1, unsynced::tree::MAX_FILES),
    };
    let view = UnsyncedView {
        at: gathered.at,
        columns: &gathered.columns,
        server: &gathered.server,
        totals: gathered.totals,
        truncated: gathered.truncated,
        dir: unsynced::dir_view(&gathered.entries, &request),
    };
    Ok(Json(view).into_response())
}

/// One device's part: its reasons, what holds for it as a whole, and whether a list was cut.
struct DevicePart {
    why: Why,
    facts: ColumnFacts,
}

async fn gather(app: &App, config: Arc<Config>, folder: &Folder) -> ApiResult<Gathered> {
    let live = Arc::new(app.live());
    let mut tasks = JoinSet::new();
    let shares = config.shares.iter().filter(|s| s.folder_id == folder.id);
    for (index, share) in shares.enumerate() {
        let Some(device) = config.devices.iter().find(|d| d.id == share.device_id) else {
            continue;
        };
        let (app, config, live) = (app.clone(), config.clone(), live.clone());
        let (folder, device, mode) = (folder.clone(), device.clone(), share.mode);
        tasks.spawn(async move {
            let part = device_part(&app, &config, &live, &folder, &device, mode).await;
            (index, part)
        });
    }
    let (hub, hub_truncated) = hub_facts(app, &config, folder).await?;
    let mut parts: Vec<(usize, DevicePart)> = Vec::new();
    while let Some(joined) = tasks.join_next().await {
        let (index, part) = joined
            .map_err(|err| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, err.to_string()))?;
        parts.push((index, part?));
    }
    parts.sort_by_key(|(index, _)| *index);
    let whys: Vec<DeviceWhy<'_>> = parts
        .iter()
        .map(|(_, p)| DeviceWhy {
            device_id: &p.facts.device_id,
            mode: p.facts.mode,
            why: &p.why,
        })
        .collect();
    let entries = unsynced::merge(&whys, &hub);
    let facts: Vec<ColumnFacts> = parts.iter().map(|(_, p)| p.facts.clone()).collect();
    let columns = unsynced::columns(&facts, &entries);
    let hub_error = live
        .hub
        .folders
        .iter()
        .find(|f| f.folder == folder.syncthing_folder_id)
        .and_then(|f| f.error.as_deref());
    Ok(Gathered {
        at: now(),
        server: unsynced::server_view(&entries, hub_error),
        totals: unsynced::totals(&entries, &columns),
        truncated: hub_truncated || parts.iter().any(|(_, p)| p.why.truncated),
        columns,
        entries,
    })
}

fn hub_failed() -> ApiError {
    ApiError::new(StatusCode::BAD_GATEWAY, "the hub did not answer")
}

/// What the hub still fetches from a device of the folder, what failed there and its conflict
/// copies; `true` when the need list was cut.
async fn hub_facts(app: &App, config: &Config, folder: &Folder) -> ApiResult<(HubFacts, bool)> {
    let hub_id = app.hub().syncthing_id.as_str();
    let client = app.hub_client();
    let id = folder.syncthing_folder_id.as_str();
    let need = client.need(id, MAX_FILES).await.map_err(|err| {
        tracing::warn!(%err, "could not ask the hub what it needs");
        hub_failed()
    })?;
    let errors = client.folder_errors(id, MAX_FILES).await.map_err(|err| {
        tracing::warn!(%err, "could not ask the hub what failed");
        hub_failed()
    })?;
    let holders: Vec<&str> = config
        .shares
        .iter()
        .filter(|s| s.folder_id == folder.id)
        .map(|s| s.device_id.as_str())
        .collect();
    let all = need.progress.iter().chain(&need.queued).chain(&need.rest);
    let truncated = all.clone().count() >= MAX_FILES as usize;
    let uploads = all
        .filter_map(|file| {
            let version = version_of(config, hub_id, &facts(file)?);
            let Some(Author::Device { id }) = &version.changed_by else {
                return None;
            };
            holders.contains(&id.as_str()).then(|| Upload {
                path: slashes(&file.name),
                device_id: id.clone(),
                version: version.clone(),
            })
        })
        .collect();
    let conflicts = app
        .conflicts()
        .remove(&folder.id)
        .unwrap_or_default()
        .into_iter()
        .map(|c| HubConflict {
            changed_by: author_of(config, hub_id, &c.modified_by),
            path: c.path,
            size: c.size,
            modified: c.modified,
        })
        .collect();
    let failed = errors
        .errors
        .into_iter()
        .map(|e| (slashes(&e.path), e.error))
        .collect();
    Ok((
        HubFacts {
            uploads,
            failed,
            conflicts,
        },
        truncated,
    ))
}

/// What the hub counts as missing on the device; `true` when the list was cut.
async fn hub_missing(
    app: &App,
    folder: &Folder,
    device: &Device,
) -> ApiResult<(Vec<HubMissing>, bool)> {
    let missing = app
        .hub_client()
        .remote_need(
            &folder.syncthing_folder_id,
            &device.syncthing_id,
            MAX_FILES + 1,
        )
        .await
        .map_err(|err| {
            tracing::warn!(%err, "could not ask the hub what a device lacks");
            hub_failed()
        })?;
    let truncated = missing.len() > MAX_FILES as usize;
    let listed = missing
        .iter()
        .take(MAX_FILES as usize)
        .filter_map(|file| {
            Some(HubMissing {
                path: slashes(&file.name),
                global: facts(file)?,
            })
        })
        .collect();
    Ok((listed, truncated))
}

/// One device: the hub's view of it, its agent's report when it can give one, and what holds
/// for it as a whole. A phone that has not taken the folder lacks all of it; that is said once.
async fn device_part(
    app: &App,
    config: &Config,
    live: &Live,
    folder: &Folder,
    device: &Device,
    mode: FolderMode,
) -> ApiResult<DevicePart> {
    let completion = live
        .hub
        .completion
        .iter()
        .find(|c| c.folder == folder.syncthing_folder_id && c.device == device.syncthing_id);
    let invited = completion.is_some_and(|c| c.share == ShareState::Offered);
    let online = if device.managed {
        app.online_devices().contains_key(&device.id)
    } else {
        phones::connected_since(device, &live.hub.connections).is_some()
    };
    let reported = live.devices.get(&device.id);
    let status = reported.and_then(|d| {
        d.folders
            .iter()
            .find(|f| f.folder == folder.syncthing_folder_id)
    });
    let can_explain = device.managed && online && reported.is_some_and(|d| d.can_explain);
    let (hub, hub_truncated) = if invited {
        (Vec::new(), false)
    } else {
        hub_missing(app, folder, device).await?
    };
    let (report, error) = if can_explain && !invited {
        let paths = hub.iter().map(|m| m.path.clone()).collect();
        match app
            .out_of_sync(
                &device.id,
                folder.syncthing_folder_id.clone(),
                paths,
                MAX_FILES,
            )
            .await
        {
            Ok(report) => (Some(report), None),
            Err(err) => (None, Some(err.to_string())),
        }
    } else {
        (None, None)
    };
    let why = explain(&Facts {
        config,
        hub_syncthing_id: &app.hub().syncthing_id,
        mode,
        hub: &hub,
        hub_truncated,
        device: report.as_ref(),
    });
    let listed = hub.len() as u64;
    let facts = ColumnFacts {
        device_id: device.id.clone(),
        mode,
        source: why.source,
        online,
        last_seen: device.last_seen,
        invited,
        folder_error: status.and_then(|s| s.error.clone()),
        unlisted: match completion {
            Some(c) if hub_truncated => c.need_items.saturating_sub(listed),
            _ => 0,
        },
        local_changes: status.and_then(|s| s.local_changes).unwrap_or(0),
        can_keep: device.managed && mode == FolderMode::ReceiveOnly,
        can_revert: can_explain && mode == FolderMode::ReceiveOnly,
        error,
    };
    Ok(DevicePart { why, facts })
}
