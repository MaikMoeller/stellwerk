//! The HTTP API the web UI uses. Everything but the session endpoints and `/api/health` needs
//! the admin; reading, and changing folders and shares, also works with an API token
//! ([`access`]).

pub mod access;
#[cfg(test)]
mod contract_tests;
mod devices;
pub(crate) use devices::needs_agent;
mod error;
mod folders;
mod health;
mod leftovers;
mod live;
pub mod origin;
mod patch;
mod phones;
mod routes;
mod session;
mod tokens;
mod versions;
mod whole;
mod why;

use axum::Router;
use axum::middleware::from_fn;
use axum::routing::{delete, get, patch, post};

pub use error::ApiError;
pub(crate) use whole::run as run_whole;

use crate::app::App;

pub fn router() -> Router<App> {
    Router::new()
        .route("/api/health", get(health::health))
        .route("/api/session", get(session::info))
        .route("/api/logout", post(session::logout))
        .route("/api/overview", get(routes::overview))
        .route("/api/folders", post(folders::create_folder))
        .route(
            "/api/folders/{id}",
            patch(folders::update_folder).delete(folders::delete_folder),
        )
        .route(
            "/api/folders/{id}/conflicts/content",
            get(routes::conflict_content),
        )
        .route(
            "/api/folders/{id}/conflicts/resolve",
            post(routes::resolve_conflict),
        )
        .route("/api/folders/{id}/versions", get(versions::list))
        .route("/api/folders/{id}/versions/content", get(versions::content))
        .route("/api/folders/{id}/versions/file", get(versions::download))
        .route(
            "/api/folders/{id}/proton-prefixes",
            get(routes::proton_prefixes),
        )
        .route(
            "/api/folders/{id}/versions/restore",
            post(versions::restore),
        )
        .route("/api/folders/{id}/devices/{device}/why", get(why::why))
        .route(
            "/api/folders/{id}/devices/{device}/revert",
            post(why::revert),
        )
        .route("/api/leftovers", get(leftovers::list))
        .route("/api/leftovers/{name}", delete(leftovers::delete))
        .route("/api/shares", post(routes::apply_shares))
        .route(
            "/api/devices/{id}",
            patch(routes::update_device).delete(routes::delete_device),
        )
        .route("/api/devices/{id}/update", post(routes::update_agent))
        .route("/api/devices/{id}/browse", get(routes::browse_device))
        .route("/api/devices/{id}/search", get(routes::search_device))
        .route(
            "/api/waiting/{fingerprint}/approve",
            post(routes::approve_waiting),
        )
        .route(
            "/api/waiting/{fingerprint}/reject",
            post(routes::reject_waiting),
        )
        .route("/api/phones", post(phones::add))
        .route(
            "/api/phones/pending/{syncthing_id}",
            delete(phones::dismiss),
        )
        .route("/api/enrollments", post(routes::create_enrollment))
        .route("/api/enrollments/status", post(routes::enrollment_status))
        .route("/api/events", get(routes::events))
        .route("/api/status", get(live::status))
        .route("/api/tokens", get(tokens::list).post(tokens::create))
        .route("/api/tokens/{id}", delete(tokens::delete))
        .route("/api/ws", get(live::ws))
        .layer(from_fn(whole::run))
        // Ohne das: Wer sich beim Raten trennt, soll nicht in der Schlange der Anmeldungen bleiben.
        .route("/api/login", post(session::login))
}
