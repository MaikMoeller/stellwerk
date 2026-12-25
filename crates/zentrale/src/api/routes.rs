//! The UI's API: overview, folders, matrix drafts, devices, pairing codes, activity.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};

use super::access::{Manager, Reader};
use super::devices::{DeviceView, device_view, needs_agent};
use super::error::{ApiError, ApiResult};
use super::session::Admin;
use stellwerk_engine::files::Keep;
use stellwerk_protocol::messages::{Directory, Matches};

use crate::agents;
use crate::app::App;
use crate::audit;
use crate::disk;
use crate::files::{self, ConflictContent};
use crate::model::{DeviceKind, Folder, Share};
use crate::pairing::{CODE_LIFETIME_SECS, code_hash, new_code};
use crate::proton;
use crate::store::{DeviceUpdate, Event, ShareChange, now};
use crate::waiting::Decision;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HubView {
    pub(super) syncthing_id: String,
    pub(super) address: String,
    /// Free space where the hub keeps the folders; `None` where it cannot be read.
    pub(super) free_bytes: Option<u64>,
    /// Whether that is so little that someone should act ([`disk::Space::is_low`]).
    pub(super) low_space: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    /// The Zentrale's release, shown at the bottom of the sidebar.
    pub(super) version: &'static str,
    pub(super) revision: u64,
    pub(super) hub: HubView,
    pub(super) devices: Vec<DeviceView>,
    pub(super) folders: Vec<Folder>,
    pub(super) shares: Vec<Share>,
}

pub async fn overview(State(app): State<App>, _: Reader) -> ApiResult<Json<Overview>> {
    let config = app.store().config().await?;
    let hub = app.hub();
    let space = disk::space(&hub.folders_dir).await;
    Ok(Json(Overview {
        version: env!("CARGO_PKG_VERSION"),
        revision: config.revision,
        hub: HubView {
            syncthing_id: hub.syncthing_id.clone(),
            address: hub.address.clone(),
            free_bytes: space.map(|space| space.free),
            low_space: space.is_some_and(disk::Space::is_low),
        },
        devices: config
            .devices
            .into_iter()
            .map(|device| device_view(&app, device))
            .collect(),
        folders: config.folders,
        shares: config.shares,
    }))
}

#[derive(Debug, Deserialize)]
pub struct Draft {
    changes: Vec<ShareChange>,
}

#[derive(Debug, Serialize)]
pub struct Revision {
    pub(super) revision: u64,
}

/// "Apply" in the matrix: all changes of the draft as one revision.
pub async fn apply_shares(
    State(app): State<App>,
    Manager(by): Manager,
    Json(draft): Json<Draft>,
) -> ApiResult<Json<Revision>> {
    let applied = app.store().apply_shares(&draft.changes).await?;
    audit::shares(&app, &by, &applied.changed).await;
    app.changed().await?;
    Ok(Json(Revision {
        revision: applied.revision,
    }))
}

#[derive(Debug, Deserialize)]
pub struct DevicePatch {
    name: Option<String>,
    kind: Option<DeviceKind>,
    approved: Option<bool>,
}

pub async fn update_device(
    State(app): State<App>,
    _: Admin,
    Path(id): Path<String>,
    Json(patch): Json<DevicePatch>,
) -> ApiResult<Json<DeviceView>> {
    if patch
        .name
        .as_deref()
        .is_some_and(|name| name.trim().is_empty())
    {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "a device needs a name",
        ));
    }
    let update = DeviceUpdate {
        name: patch.name.map(|name| name.trim().to_string()),
        kind: patch.kind,
        approved: patch.approved,
    };
    let before = app.store().device(&id).await?;
    let device = app.store().update_device(&id, &update).await?;
    audit::device_updated(&app, &before, &device).await;
    app.changed().await?;
    Ok(Json(device_view(&app, device)))
}

pub async fn delete_device(
    State(app): State<App>,
    _: Admin,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    let device = app.store().device(&id).await?;
    app.store().delete_device(&id).await?;
    if device.managed {
        app.turn_away(&device.syncthing_id);
    }
    audit::named(&app, "device_removed", &device.name).await;
    app.changed().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
pub struct BrowseQuery {
    #[serde(default)]
    path: String,
}

/// Asks the device's agent to update itself; answers when the new version is in place.
pub async fn update_agent(
    State(app): State<App>,
    _: Admin,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    needs_agent(&app.store().device(&id).await?)?;
    if !app.live().devices.get(&id).is_some_and(|d| d.can_update) {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "this agent cannot update itself",
        ));
    }
    app.update_agent(&id).await?;
    audit::agent_updated(&app, &id).await;
    Ok(StatusCode::NO_CONTENT)
}

/// The folder picker: a directory on the device, its home directory for an empty `path`.
pub async fn browse_device(
    State(app): State<App>,
    _: Reader,
    Path(id): Path<String>,
    Query(query): Query<BrowseQuery>,
) -> ApiResult<Json<Directory>> {
    needs_agent(&app.store().device(&id).await?)?;
    Ok(Json(app.browse(&id, query.path).await?))
}

#[derive(Debug, Deserialize)]
pub struct SearchQuery {
    q: String,
    #[serde(default)]
    path: String,
}

/// Directories on the device whose name matches `q`, below `path` (its home directory when
/// empty): where are the files a script or assistant was asked to sync?
pub async fn search_device(
    State(app): State<App>,
    _: Reader,
    Path(id): Path<String>,
    Query(query): Query<SearchQuery>,
) -> ApiResult<Json<Matches>> {
    if query.q.trim().is_empty() {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "the search needs a name",
        ));
    }
    needs_agent(&app.store().device(&id).await?)?;
    Ok(Json(app.search(&id, query.path, query.q).await?))
}

/// LAN pairing: lets a waiting agent in as a new device.
pub async fn approve_waiting(
    State(app): State<App>,
    _: Admin,
    Path(fingerprint): Path<String>,
) -> ApiResult<StatusCode> {
    decide_waiting(&app, &fingerprint, Decision::Approve).await
}

/// LAN pairing: turns a waiting agent away until the Zentrale restarts.
pub async fn reject_waiting(
    State(app): State<App>,
    _: Admin,
    Path(fingerprint): Path<String>,
) -> ApiResult<StatusCode> {
    decide_waiting(&app, &fingerprint, Decision::Reject).await
}

async fn decide_waiting(app: &App, fingerprint: &str, decision: Decision) -> ApiResult<StatusCode> {
    if agents::decide(app, fingerprint, decision).await? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(ApiError::new(
            StatusCode::NOT_FOUND,
            "this device is no longer waiting",
        ))
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Enrollment {
    pub(super) code: String,
    pub(super) expires_at: i64,
    /// The release whose agent and install script the pairing command fetches: the agent
    /// must speak this Zentrale's protocol.
    pub(super) version: &'static str,
    /// The private CA's fingerprint for the command, when the Zentrale has one ([`crate::ca`]).
    pub(super) ca_sha256: Option<String>,
}

/// "Pair device": a new one-time code. Only its hash is stored.
pub async fn create_enrollment(
    State(app): State<App>,
    _: Admin,
) -> ApiResult<(StatusCode, Json<Enrollment>)> {
    let code = new_code();
    let expires_at = now() + CODE_LIFETIME_SECS;
    app.store()
        .create_enrollment(&code_hash(&code), expires_at)
        .await?;
    audit::named(&app, "code_created", "").await;
    Ok((
        StatusCode::CREATED,
        Json(Enrollment {
            code,
            expires_at,
            version: env!("CARGO_PKG_VERSION"),
            ca_sha256: app.ca().map(|ca| ca.sha256.clone()),
        }),
    ))
}

#[derive(Debug, Deserialize)]
pub struct EnrollmentQuery {
    code: String,
}

#[derive(Debug, Serialize)]
pub struct EnrollmentStatus {
    pub(super) device: Option<DeviceView>,
}

/// Whether a device has used the code yet; the pairing dialog polls this. A POST, so the
/// code does not end up in access logs.
pub async fn enrollment_status(
    State(app): State<App>,
    _: Admin,
    Json(query): Json<EnrollmentQuery>,
) -> ApiResult<Json<EnrollmentStatus>> {
    let device = match app.store().enrolled_device(&code_hash(&query.code)).await? {
        Some(id) => Some(device_view(&app, app.store().device(&id).await?)),
        None => None,
    };
    Ok(Json(EnrollmentStatus { device }))
}

#[derive(Debug, Deserialize)]
pub struct EventQuery {
    limit: Option<u32>,
}

pub async fn events(
    State(app): State<App>,
    _: Reader,
    Query(query): Query<EventQuery>,
) -> ApiResult<Json<Vec<Event>>> {
    let limit = query.limit.unwrap_or(50).min(500);
    Ok(Json(app.store().events(limit).await?))
}

#[derive(Debug, Deserialize)]
pub struct PathQuery {
    path: String,
}

pub async fn conflict_content(
    State(app): State<App>,
    _: Admin,
    Path(id): Path<String>,
    Query(query): Query<PathQuery>,
) -> ApiResult<Json<ConflictContent>> {
    Ok(Json(files::content(&app, &id, &query.path).await?))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum KeepChoice {
    Original,
    Copy,
    Newer,
    Both,
}

#[derive(Debug, Deserialize)]
pub struct Resolution {
    path: String,
    keep: KeepChoice,
}

pub async fn resolve_conflict(
    State(app): State<App>,
    _: Admin,
    Path(id): Path<String>,
    Json(resolution): Json<Resolution>,
) -> ApiResult<StatusCode> {
    let keep = match resolution.keep {
        KeepChoice::Original => Keep::Original,
        KeepChoice::Copy => Keep::Copy,
        KeepChoice::Newer => Keep::Newer,
        KeepChoice::Both => Keep::Both,
    };
    files::resolve(&app, &id, &resolution.path, keep).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Die Proton-Prefixe im Ordner auf dem Hub, für die Vorlage „Spiel (Proton)“ bei den Mustern.
pub async fn proton_prefixes(
    State(app): State<App>,
    _: Reader,
    Path(id): Path<String>,
) -> ApiResult<Json<Vec<String>>> {
    Ok(Json(proton::prefixes(&app, &id).await?))
}
