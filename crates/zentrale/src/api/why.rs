//! Why a folder is not at 100 % on a device, and giving up a device's own changes.
//!
//! The hub's `/rest/db/remoteneed` names the files it counts as missing there; the device's
//! agent, when it is online and can, says what each one is on its side (`ServerMessage::
//! OutOfSync`). [`crate::why::explain`] turns both into reasons.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use stellwerk_engine::out_of_sync::{facts, slashes};
use stellwerk_protocol::FolderMode;
use stellwerk_protocol::out_of_sync::MAX_FILES;

use super::access::Reader;
use super::devices::needs_agent;
use super::error::{ApiError, ApiResult};
use super::session::Admin;
use crate::app::App;
use crate::audit;
use crate::model::{Config, Device, Folder};
use crate::why::{Facts, HubMissing, Why, explain};

/// How many files are listed without `limit`.
const DEFAULT_LIMIT: u32 = 1_000;

#[derive(Debug, Deserialize)]
pub struct WhyQuery {
    limit: Option<u32>,
}

/// The answer: the reasons, and what the device can do about them.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WhyView {
    #[serde(flatten)]
    pub(super) why: Why,
    /// The device's agent can give up its local changes ([`revert`]).
    pub(super) can_revert: bool,
    /// Why the device itself could not be asked, if it was online and should have answered.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) device_error: Option<String>,
}

/// The folder, the device and how it holds the folder.
fn share<'a>(
    config: &'a Config,
    folder_id: &str,
    device_id: &str,
) -> ApiResult<(&'a Folder, &'a Device, FolderMode)> {
    let not_found = |what: &str| ApiError::new(StatusCode::NOT_FOUND, format!("{what} not found"));
    let folder = config
        .folders
        .iter()
        .find(|f| f.id == folder_id)
        .ok_or_else(|| not_found("folder"))?;
    let device = config
        .devices
        .iter()
        .find(|d| d.id == device_id)
        .ok_or_else(|| not_found("device"))?;
    let mode = config
        .shares
        .iter()
        .find(|s| s.folder_id == folder_id && s.device_id == device_id)
        .map(|s| s.mode)
        .ok_or_else(|| not_found("share"))?;
    Ok((folder, device, mode))
}

/// `GET /api/folders/{id}/devices/{device}/why?limit=`
pub async fn why(
    State(app): State<App>,
    _: Reader,
    Path((folder_id, device_id)): Path<(String, String)>,
    Query(query): Query<WhyQuery>,
) -> ApiResult<Json<WhyView>> {
    let config = app.store().config().await?;
    let (folder, device, mode) = share(&config, &folder_id, &device_id)?;
    let limit = query.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_FILES);
    let missing = app
        .hub_client()
        .remote_need(&folder.syncthing_folder_id, &device.syncthing_id, limit + 1)
        .await
        .map_err(|err| {
            tracing::warn!(%err, "could not ask the hub what a device lacks");
            ApiError::new(StatusCode::BAD_GATEWAY, "the hub did not answer")
        })?;
    let hub_truncated = missing.len() > limit as usize;
    let hub: Vec<HubMissing> = missing
        .iter()
        .take(limit as usize)
        .filter_map(|file| {
            Some(HubMissing {
                path: slashes(&file.name),
                global: facts(file)?,
            })
        })
        .collect();
    let can_explain = app.online_devices().contains_key(&device.id)
        && app
            .live()
            .devices
            .get(&device.id)
            .is_some_and(|d| d.can_explain);
    let (report, device_error) = if can_explain {
        let paths = hub.iter().map(|m| m.path.clone()).collect();
        match app
            .out_of_sync(&device.id, folder.syncthing_folder_id.clone(), paths, limit)
            .await
        {
            Ok(report) => (Some(report), None),
            Err(err) => (None, Some(err.to_string())),
        }
    } else {
        (None, None)
    };
    let why = explain(&Facts {
        config: &config,
        hub_syncthing_id: &app.hub().syncthing_id,
        mode,
        hub: &hub,
        hub_truncated,
        device: report.as_ref(),
    });
    Ok(Json(WhyView {
        why,
        can_revert: can_explain && mode == FolderMode::ReceiveOnly,
        device_error,
    }))
}

#[derive(Debug, Serialize)]
pub struct RevertView {
    /// Where the device keeps a copy of each file it gave up, relative to the folder.
    pub(super) backups: Vec<String>,
}

/// `POST /api/folders/{id}/devices/{device}/revert`: the device gives up its own changes in a
/// folder it only receives and takes everyone else's version. Only with the browser login.
pub async fn revert(
    State(app): State<App>,
    _: Admin,
    Path((folder_id, device_id)): Path<(String, String)>,
) -> ApiResult<Json<RevertView>> {
    let config = app.store().config().await?;
    let (folder, device, mode) = share(&config, &folder_id, &device_id)?;
    if mode != FolderMode::ReceiveOnly {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "only a device that only receives keeps changes of its own",
        ));
    }
    needs_agent(device)?;
    if !app
        .live()
        .devices
        .get(&device.id)
        .is_some_and(|d| d.can_explain)
    {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "this agent cannot revert; update it",
        ));
    }
    let reverted = app
        .revert(&device.id, folder.syncthing_folder_id.clone())
        .await?;
    audit::reverted(&app, &device.id, &folder.id).await;
    Ok(Json(RevertView {
        backups: reverted.backups,
    }))
}
