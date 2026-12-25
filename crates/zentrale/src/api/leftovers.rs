//! Reste auf dem Server ([`crate::leftovers`]): sehen darf sie, wer lesen darf; löschen nur die
//! Anmeldung im Browser, wie das Entfernen eines Ordners.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;

use super::access::Reader;
use super::error::ApiResult;
use super::session::Admin;
use crate::app::App;
use crate::audit;
use crate::leftovers::{self, Leftover};

pub async fn list(State(app): State<App>, _: Reader) -> ApiResult<Json<Vec<Leftover>>> {
    Ok(Json(leftovers::list(&app).await?))
}

pub async fn delete(
    State(app): State<App>,
    _: Admin,
    Path(name): Path<String>,
) -> ApiResult<StatusCode> {
    leftovers::delete(&app, &name).await?;
    audit::named(&app, "copy_removed", &name).await;
    Ok(StatusCode::NO_CONTENT)
}
