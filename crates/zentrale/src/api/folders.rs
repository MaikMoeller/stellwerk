//! Create, rename and remove folders.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};

use super::access::{Manager, bearer};
use super::error::{ApiError, ApiResult};
use super::session::Admin;
use crate::app::App;
use crate::audit;
use crate::leftovers;
use crate::model::Folder;
use crate::store::{FolderUpdate, now};

#[derive(Debug, Deserialize)]
pub struct NewFolder {
    label: String,
}

pub async fn create_folder(
    State(app): State<App>,
    Manager(by): Manager,
    Json(body): Json<NewFolder>,
) -> ApiResult<(StatusCode, Json<Folder>)> {
    let folder = app.store().create_folder(&body.label, now()).await?;
    audit::folder_created(&app, &by, &folder.id).await;
    app.changed().await?;
    Ok((StatusCode::CREATED, Json(folder)))
}

/// Name and ignore patterns may come from a token with "manage"; how long the hub keeps versions
/// only from the browser: shorter deletes old versions, and off keeps no new ones. A restore or a
/// removal needs the login too.
pub async fn update_folder(
    State(app): State<App>,
    Manager(by): Manager,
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
    let folders = app.store().config().await?.folders;
    let before = folders.into_iter().find(|folder| folder.id == id);
    app.store().update_folder(&id, &update).await?;
    if let Some(before) = &before {
        audit::folder_updated(&app, &by, before).await;
    }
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

/// Was aus der Kopie auf dem Hub wurde, wenn sie mitgelöscht werden sollte.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Removed {
    /// `false`: Der Ordner ist entfernt, seine Kopie liegt aber noch unter den Resten.
    pub(super) hub_copy_deleted: bool,
}

/// `204`, oder mit `?hubCopy=delete` die Antwort, ob die Kopie weg ist ([`Removed`]).
pub async fn delete_folder(
    State(app): State<App>,
    _: Admin,
    Path(id): Path<String>,
    Query(removal): Query<Removal>,
) -> ApiResult<Response> {
    let config = app.store().config().await?;
    let folder = config.folders.into_iter().find(|folder| folder.id == id);
    app.store().delete_folder(&id).await?;
    if let Some(folder) = &folder {
        audit::named(&app, "folder_removed", &folder.label).await;
    }
    app.changed().await?;
    let (Some(folder), Some("delete")) = (folder, removal.hub_copy.as_deref()) else {
        return Ok(StatusCode::NO_CONTENT.into_response());
    };
    // The folder is gone either way, so this is no error; a copy the hub does not let go of in
    // time stays a leftover, and the answer says so.
    let deleted = leftovers::delete_once_dropped(&app, &folder.syncthing_folder_id).await;
    match &deleted {
        Ok(()) => audit::named(&app, "copy_removed", &folder.label).await,
        Err(err) => {
            tracing::warn!(%err, folder = %folder.syncthing_folder_id, "the copy on the hub stays a leftover");
        }
    }
    let removed = Removed {
        hub_copy_deleted: deleted.is_ok(),
    };
    Ok(Json(removed).into_response())
}
