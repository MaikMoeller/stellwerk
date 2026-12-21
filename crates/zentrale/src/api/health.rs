//! `GET /api/health` ohne Anmeldung, für `HEALTHCHECK` im Image und Überwachung von außen: `200`,
//! wenn die Datenbank und das Hub-Syncthing antworten, sonst `503`. Ohne Angaben über Version
//! oder Zustand, damit er von außen nichts verrät.

use std::time::Duration;

use axum::extract::State;
use axum::http::StatusCode;

use crate::app::App;

/// Länger wartet die Prüfung nicht auf den Hub; Docker bricht nach 30 Sekunden ab.
const HUB_TIMEOUT: Duration = Duration::from_secs(5);

pub async fn health(State(app): State<App>) -> StatusCode {
    let database = app.store().revision().await.is_ok();
    let hub = matches!(
        tokio::time::timeout(HUB_TIMEOUT, app.hub_client().ping()).await,
        Ok(Ok(()))
    );
    if database && hub {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    }
}
