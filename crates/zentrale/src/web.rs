//! The web UI from `web/dist`, embedded in release builds. Unknown paths outside `/api` get
//! `index.html`, so the UI's own routes work on reload. Text goes out as gzip; the API does not, so
//! that the size of an answer never tells anything about secrets in it.

use std::collections::BTreeMap;
use std::io::Write;
use std::sync::{Mutex, PoisonError};

use axum::body::Bytes;
use axum::http::{HeaderMap, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use flate2::Compression;
use flate2::write::GzEncoder;
use rust_embed::RustEmbed;

#[derive(RustEmbed)]
#[folder = "../../web/dist"]
#[allow_missing = true]
struct Assets;

pub async fn serve(uri: Uri, headers: HeaderMap) -> Response {
    let path = uri.path().trim_start_matches('/');
    if path == "api" || path.starts_with("api/") {
        return StatusCode::NOT_FOUND.into_response();
    }
    let gzip = takes_gzip(&headers);
    match file(path, gzip).or_else(|| file("index.html", gzip)) {
        Some(_) if is_missing_asset(path, |path| Assets::get(path).is_some()) => {
            StatusCode::NOT_FOUND.into_response()
        }
        Some(response) => response,
        None => (
            StatusCode::NOT_FOUND,
            "The web UI is not built: run `bun run --filter web build`, then build the Zentrale again.",
        )
            .into_response(),
    }
}

/// Ob `path` nach einer Datei der Oberfläche fragt, die es nicht gibt, etwa weil ein offener Tab
/// nach einem Update einen Teil der alten Version nachlädt. Die Startseite wäre da keine Antwort,
/// sondern HTML, wo der Browser ein Skript erwartet.
fn is_missing_asset(path: &str, exists: impl Fn(&str) -> bool) -> bool {
    path.starts_with("assets/") && !exists(path)
}

/// Files from this size on are worth compressing.
const GZIP_FROM: usize = 1024;

fn file(path: &str, gzip: bool) -> Option<Response> {
    let path = if path.is_empty() { "index.html" } else { path };
    let asset = Assets::get(path)?;
    let mime = asset.metadata.mimetype();
    let hash = asset.metadata.sha256_hash();
    Some(answer(path, mime, hash, asset.data.into_owned(), gzip))
}

fn answer(path: &str, mime: &str, hash: [u8; 32], data: Vec<u8>, gzip: bool) -> Response {
    // Vite puts a content hash into every file under assets/; index.html must always be fresh.
    let cache = if path.starts_with("assets/") {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    // The list of licenses is plain text, which can't name its encoding itself
    let charset = if mime.starts_with("text/") {
        "; charset=utf-8"
    } else {
        ""
    };
    let headers = [
        (header::CONTENT_TYPE, format!("{mime}{charset}")),
        (header::CACHE_CONTROL, cache.to_string()),
        (header::VARY, "accept-encoding".to_string()),
    ];
    if gzip && data.len() >= GZIP_FROM && compressible(mime) {
        let encoding = [(header::CONTENT_ENCODING, "gzip")];
        return (headers, encoding, compressed(hash, &data)).into_response();
    }
    (headers, data).into_response()
}

/// Text; images and fonts are compressed already.
fn compressible(mime: &str) -> bool {
    mime.starts_with("text/")
        || ["javascript", "json", "svg+xml"]
            .iter()
            .any(|kind| mime.ends_with(kind))
}

/// Whether the browser takes gzip: named, and not refused with a quality of zero.
fn takes_gzip(headers: &HeaderMap) -> bool {
    let accepted = headers
        .get(header::ACCEPT_ENCODING)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    accepted.split(',').any(|encoding| {
        let mut parts = encoding.split(';').map(str::trim);
        let named = parts.next().is_some_and(|n| n.eq_ignore_ascii_case("gzip"));
        let refused = parts
            .filter_map(|p| p.strip_prefix("q=")?.parse::<f32>().ok())
            .any(|quality| quality <= 0.0);
        named && !refused
    })
}

/// `data` as gzip, kept under its `hash`: the few files of the UI are compressed once each.
fn compressed(hash: [u8; 32], data: &[u8]) -> Bytes {
    static KEPT: Mutex<BTreeMap<[u8; 32], Bytes>> = Mutex::new(BTreeMap::new());
    let mut kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    let gzipped = kept.entry(hash).or_insert_with(|| {
        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        let written = encoder.write_all(data).and_then(|()| encoder.finish());
        written.expect("writing to memory does not fail").into()
    });
    gzipped.clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_part_of_the_ui_is_not_answered_with_the_start_page() {
        let exists = |path: &str| path == "assets/a.js";
        assert!(is_missing_asset("assets/old.js", exists));
        assert!(!is_missing_asset("assets/a.js", exists));
        assert!(
            !is_missing_asset("folders/abc", exists),
            "a route of the UI"
        );
    }

    fn accepting(value: &'static str) -> HeaderMap {
        HeaderMap::from_iter([(header::ACCEPT_ENCODING, value.parse().unwrap())])
    }

    #[test]
    fn only_browsers_that_take_gzip_get_it() {
        for value in ["gzip", "br, gzip;q=0.8", "deflate,GZIP"] {
            assert!(takes_gzip(&accepting(value)), "{value}");
        }
        for value in ["", "br", "gzip;q=0", "br, gzip; q=0.0"] {
            assert!(!takes_gzip(&accepting(value)), "{value}");
        }
        assert!(!takes_gzip(&HeaderMap::new()));
    }

    #[test]
    fn text_is_compressed_and_images_are_not() {
        for mime in [
            "text/css",
            "text/javascript",
            "application/json",
            "image/svg+xml",
        ] {
            assert!(compressible(mime), "{mime}");
        }
        for mime in ["image/png", "font/woff2"] {
            assert!(!compressible(mime), "{mime}");
        }
    }

    #[test]
    fn what_is_compressed_unpacks_to_the_same() {
        let data = b"stellwerk ".repeat(500);
        let gzipped = compressed([1; 32], &data);
        assert!(gzipped.len() < data.len() / 10);
        let mut unpacked = Vec::new();
        std::io::Read::read_to_end(&mut flate2::read::GzDecoder::new(&*gzipped), &mut unpacked)
            .unwrap();
        assert_eq!(unpacked, data);
    }

    #[test]
    fn text_names_its_encoding() {
        let sent = |mime: &str| {
            let response = answer("a", mime, [0; 32], b"Geist \xc2\xa9".to_vec(), false);
            response.headers()[header::CONTENT_TYPE].clone()
        };
        assert_eq!(sent("text/plain"), "text/plain; charset=utf-8");
        assert_eq!(sent("font/woff2"), "font/woff2");
    }

    async fn sent(data: &[u8], gzip: bool) -> (HeaderMap, Bytes) {
        let hash = [u8::try_from(data.len() % 251).unwrap(); 32];
        let response = answer("assets/a.js", "text/javascript", hash, data.to_vec(), gzip);
        let headers = response.headers().clone();
        let body = axum::body::to_bytes(response.into_body(), usize::MAX).await;
        (headers, body.unwrap())
    }

    /// Without the header, the browser would take the packed bytes for a script.
    #[tokio::test]
    async fn a_compressed_answer_says_so() {
        let data = b"stellwerk ".repeat(500);
        let (headers, body) = sent(&data, true).await;
        assert_eq!(headers[header::CONTENT_ENCODING], "gzip");
        assert_eq!(headers[header::VARY], "accept-encoding");
        assert!(body.len() < data.len());
        for (data, gzip) in [(&data[..], false), (b"short", true)] {
            let (headers, body) = sent(data, gzip).await;
            assert!(!headers.contains_key(header::CONTENT_ENCODING));
            assert_eq!(headers[header::VARY], "accept-encoding");
            assert_eq!(body, data);
        }
    }
}
