//! A device gives up its own changes in a folder it only receives.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use serde::Serialize;
use stellwerk_protocol::FolderMode;

use super::devices::needs_agent;
use super::error::{ApiError, ApiResult};
use super::session::Admin;
use crate::app::App;
use crate::model::{Config, Device, Folder};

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

#[derive(Debug, Serialize)]
pub struct RevertView {
    /// Where the device keeps a copy of each file it gave up, relative to the folder.
    backups: Vec<String>,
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
    app.unsynced().forget(&folder.id);
    Ok(Json(RevertView {
        backups: reverted.backups,
    }))
}
