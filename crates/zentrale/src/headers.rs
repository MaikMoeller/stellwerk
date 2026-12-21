//! Sicherheits-Header an jeder Antwort, damit sie auch ohne Proxy gelten: keine Frames fremder
//! Seiten (Clickjacking auf „Anwenden“ oder „Freigeben“) und eine zweite Verteidigungslinie
//! gegen eingeschleustes Skript. Kein HSTS: TLS kommt vom Proxy.

use axum::http::{HeaderName, HeaderValue, header};
use axum::response::Response;

/// Skripte nur aus dem eigenen Build. Stile auch inline: `react-remove-scroll` (Dialoge) legt
/// zur Laufzeit ein `<style>` an. `connect-src 'self'` schließt `ws:`/`wss:` desselben Hosts für
/// `/api/ws` ein (CSP Level 3, „Does url match expression in origin with redirect count?“).
pub const CONTENT_SECURITY_POLICY: &str = "default-src 'self'; script-src 'self'; \
     style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self'; \
     connect-src 'self'; object-src 'none'; base-uri 'self'; form-action 'self'; \
     frame-ancestors 'none'";

const HEADERS: [(HeaderName, &str); 4] = [
    (header::CONTENT_SECURITY_POLICY, CONTENT_SECURITY_POLICY),
    (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
    (header::REFERRER_POLICY, "no-referrer"),
    // Für Browser ohne frame-ancestors.
    (header::X_FRAME_OPTIONS, "DENY"),
];

/// Setzt die Header, die eine Antwort noch nicht selbst trägt.
pub async fn add(mut response: Response) -> Response {
    let headers = response.headers_mut();
    for (name, value) in HEADERS {
        headers
            .entry(name)
            .or_insert(HeaderValue::from_static(value));
    }
    response
}
