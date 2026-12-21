//! Create, rename and remove folders.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use serde::Deserialize;

use super::access::{Manager, bearer};
use super::error::{ApiError, ApiResult};
use super::session::Admin;
use crate::app::App;
use crate::leftovers;
use crate::model::Folder;
use crate::store::{FolderUpdate, now};

#[derive(Debug, Deserialize)]
pub struct NewFolder {
    label: String,
}

pub async fn create_folder(
    State(app): State<App>,
    _: Manager,
    Json(body): Json<NewFolder>,
) -> ApiResult<(StatusCode, Json<Folder>)> {
    let folder = app.store().create_folder(&body.label, now()).await?;
    app.changed().await?;
    Ok((StatusCode::CREATED, Json(folder)))
}

/// Name and ignore patterns may come from a token with "manage"; how long the hub keeps versions
/// only from the browser, because shorter or off deletes old versions, like a restore or a
/// removal, which need the login too.
pub async fn update_folder(
    State(app): State<App>,
    _: Manager,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(update): Json<FolderUpdate>,
) -> ApiResult<StatusCode> {
    if update.versioning.is_some() && bearer(&headers).is_some() {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "how long versions are kept is set in the browser, not with an API token",
        ));
    }
    app.store().update_folder(&id, &update).await?;
    app.changed().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Removal {
    /// `delete`: the hub's copy with its versions goes too, once the hub has dropped the folder.
    /// Anything else keeps it, and it shows up among the leftovers.
    #[serde(default)]
    hub_copy: Option<String>,
}

pub async fn delete_folder(
    State(app): State<App>,
    _: Admin,
    Path(id): Path<String>,
    Query(removal): Query<Removal>,
) -> ApiResult<StatusCode> {
    let config = app.store().config().await?;
    let syncthing_id = config
        .folders
        .iter()
        .find(|folder| folder.id == id)
        .map(|folder| folder.syncthing_folder_id.clone());
    app.store().delete_folder(&id).await?;
    app.changed().await?;
    // The folder is gone either way; a copy the hub does not let go of in time stays a leftover.
    if let (Some(syncthing_id), Some("delete")) = (syncthing_id, removal.hub_copy.as_deref())
        && let Err(err) = leftovers::delete_once_dropped(&app, &syncthing_id).await
    {
        tracing::warn!(%err, folder = %syncthing_id, "the copy on the hub stays a leftover");
    }
    Ok(StatusCode::NO_CONTENT)
}
