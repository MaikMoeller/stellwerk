//! A Zentrale behind a private CA (e.g. Caddy's `tls internal`): `--ca-cert` names the CA's
//! certificate, the Zentrale serves it at `/ca.crt`, and the pairing dialog puts its
//! fingerprint into the command, so a new device can trust it (`stellwerk_protocol::ca`).

use std::path::Path;

use anyhow::Context;
use axum::extract::State;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use stellwerk_protocol::ca::{fingerprint, first_certificate};

use crate::app::App;

/// The CA devices are told to trust.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ca {
    pub pem: String,
    /// SHA-256 of the certificate, lowercase hex.
    pub sha256: String,
}

/// The CA from a PEM file; only its first certificate counts.
pub fn load(path: &Path) -> anyhow::Result<Ca> {
    let pem = std::fs::read_to_string(path)
        .with_context(|| format!("reading the CA certificate {}", path.display()))?;
    if pem.contains("PRIVATE KEY-----") {
        // Bis v0.5.0 ging die ganze Datei hinaus.
        tracing::warn!(
            path = %path.display(),
            "the file for --ca-cert also holds a private key; only the certificate is served, but \
             versions up to 0.5.0 served the whole file at /ca.crt: replace that key and give a \
             file with only the certificate"
        );
    }
    from_pem(pem).with_context(|| format!("{} holds no PEM certificate", path.display()))
}

/// Die CA aus dem ersten Zertifikat in `pem`, neu geschrieben: Was sonst in der Datei steht, geht
/// niemanden etwas an, denn [`serve`] antwortet ohne Anmeldung.
pub fn from_pem(pem: String) -> Option<Ca> {
    let der = first_certificate(&pem)?;
    Some(Ca {
        pem: to_pem(&der),
        sha256: fingerprint(&der),
    })
}

/// PEM mit 64 Zeichen je Zeile (RFC 7468).
fn to_pem(der: &[u8]) -> String {
    let base64 = STANDARD.encode(der);
    let lines: String = base64
        .as_bytes()
        .chunks(64)
        .map(|line| String::from_utf8_lossy(line) + "\n")
        .collect();
    format!("-----BEGIN CERTIFICATE-----\n{lines}-----END CERTIFICATE-----\n")
}

/// `GET /ca.crt`, without login: a device fetches it before it trusts the connection and
/// checks it against the fingerprint from the pairing command.
pub async fn serve(State(app): State<App>) -> Response {
    match app.ca() {
        Some(ca) => (
            [(header::CONTENT_TYPE, "application/x-pem-file")],
            ca.pem.clone(),
        )
            .into_response(),
        None => (StatusCode::NOT_FOUND, "no private CA configured").into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CERTIFICATE: &str =
        "-----BEGIN CERTIFICATE-----\nY2VydGlmaWNhdGU=\n-----END CERTIFICATE-----\n";

    /// `/ca.crt` ist ohne Anmeldung erreichbar.
    #[test]
    fn only_the_certificate_leaves_a_combined_file() {
        let key = "-----BEGIN PRIVATE KEY-----\nc2VjcmV0\n-----END PRIVATE KEY-----\n";
        for combined in [
            format!("{key}{CERTIFICATE}"),
            format!("{CERTIFICATE}{key}"),
            format!("subject=CN = test\n{CERTIFICATE}{CERTIFICATE}"),
        ] {
            let ca = from_pem(combined).unwrap();
            assert_eq!(ca.pem, CERTIFICATE);
            assert_eq!(ca.sha256, fingerprint(b"certificate"));
        }
    }

    #[test]
    fn a_long_certificate_is_wrapped_and_stays_the_same() {
        let der = [7u8; 500];
        let one_line = format!(
            "-----BEGIN CERTIFICATE-----\n{}\n-----END CERTIFICATE-----",
            STANDARD.encode(der)
        );
        let ca = from_pem(one_line).unwrap();
        assert!(ca.pem.lines().all(|line| line.len() <= 64), "{}", ca.pem);
        assert_eq!(first_certificate(&ca.pem).unwrap(), der);
    }
}
