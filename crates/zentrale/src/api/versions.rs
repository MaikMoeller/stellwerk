//! Versionen eines Ordners auf dem Hub: Liste, Vorschau, Herunterladen, Wiederherstellen. Nur für
//! den Admin: Wiederherstellen ändert Dateien auf allen Geräten, und die Inhalte sind privat.

use axum::Json;
use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use tokio_util::io::ReaderStream;

use super::error::{ApiError, ApiResult};
use super::session::Admin;
use crate::app::App;
use crate::versions::{self, FileVersions, VersionContent, VersionRef};

pub async fn list(
    State(app): State<App>,
    _: Admin,
    Path(id): Path<String>,
) -> ApiResult<Json<Vec<FileVersions>>> {
    Ok(Json(versions::list(&app, &id).await?))
}

#[derive(Debug, Deserialize)]
pub struct Restore {
    versions: Vec<VersionRef>,
}

pub async fn restore(
    State(app): State<App>,
    _: Admin,
    Path(id): Path<String>,
    Json(restore): Json<Restore>,
) -> ApiResult<StatusCode> {
    versions::restore(&app, &id, &restore.versions).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn content(
    State(app): State<App>,
    _: Admin,
    Path(id): Path<String>,
    Query(version): Query<VersionRef>,
) -> ApiResult<Json<VersionContent>> {
    Ok(Json(versions::content(&app, &id, &version).await?))
}

/// Die Datei einer Version, immer als Anhang: Der Browser zeigt sie nie selbst an, auch kein HTML
/// oder SVG, das ein Gerät in den Ordner gelegt hat.
pub async fn download(
    State(app): State<App>,
    _: Admin,
    Path(id): Path<String>,
    Query(version): Query<VersionRef>,
) -> ApiResult<Response> {
    let (path, name) = versions::file(&app, &id, &version).await?;
    let file = tokio::fs::File::open(&path)
        .await
        .map_err(|err| ApiError::from(crate::files::FilesError::Failed(err.to_string())))?;
    let length = file.metadata().await.map(|m| m.len()).ok();
    let headers = [
        (header::CONTENT_TYPE, "application/octet-stream".to_string()),
        (header::CONTENT_DISPOSITION, attachment(&name)),
        (header::CACHE_CONTROL, "no-store".to_string()),
    ];
    let mut response = (headers, Body::from_stream(ReaderStream::new(file))).into_response();
    if let Some(length) = length {
        response
            .headers_mut()
            .insert(header::CONTENT_LENGTH, length.into());
    }
    Ok(response)
}

/// `attachment` mit dem Namen nach RFC 6266: ASCII als Ersatz, der echte Name UTF-8-kodiert.
fn attachment(name: &str) -> String {
    let fallback: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_graphic() && c != '"' && c != '\\' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let encoded: String = name
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect();
    format!("attachment; filename=\"{fallback}\"; filename*=UTF-8''{encoded}")
}

#[cfg(test)]
mod tests {
    use super::attachment;

    #[test]
    fn file_names_cannot_break_the_header() {
        assert_eq!(
            attachment("Bericht.pdf"),
            "attachment; filename=\"Bericht.pdf\"; filename*=UTF-8''Bericht.pdf"
        );
        assert_eq!(
            attachment("a\"b\r\nX: y ä.txt"),
            "attachment; filename=\"a_b__X:_y__.txt\"; filename*=UTF-8''a%22b%0D%0AX%3A%20y%20%C3%A4.txt"
        );
    }
}
