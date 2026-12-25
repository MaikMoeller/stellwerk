//! Ob eine Anfrage aus einer Seite derselben Herkunft kommt. Für `/mcp` und den Live-WebSocket
//! der Oberfläche: Für WebSockets gilt die Same-Origin-Policy nicht, und `SameSite=Strict` lässt
//! das Cookie auch von einer anderen Subdomain derselben Site mitgehen (RFC 6455, 10.2).

use axum::http::{HeaderMap, header};

/// A page on another host must not call the server through the browser (MCP "Security
/// Warning" under Streamable HTTP; RFC 6455, 10.2 for WebSockets). This does not stop DNS
/// rebinding, where Origin and Host agree; the bearer token or the session cookie of this host
/// does. Requests without `Origin` come from programs, not pages. Behind a proxy
/// `X-Forwarded-Host` is the own host, and where the proxy names its scheme in
/// `X-Forwarded-Proto`, a page over another scheme (http next to https) is another origin. Ports
/// are not compared: a proxy may forward from another port than the one the page shows.
pub fn same_origin(headers: &HeaderMap) -> bool {
    let Some(origin) = headers.get(header::ORIGIN) else {
        return true;
    };
    if !same_scheme(origin.to_str().unwrap_or_default(), headers) {
        return false;
    }
    let host = |text: &str| {
        let authority = text.split_once("://").map_or(text, |(_, rest)| rest);
        let authority = authority.split('/').next().unwrap_or_default();
        authority
            .rsplit_once(':')
            .filter(|(_, port)| port.chars().all(|c| c.is_ascii_digit()))
            .map_or(authority, |(name, _)| name)
            .to_ascii_lowercase()
    };
    let own = forwarded(headers, "x-forwarded-host")
        .or_else(|| headers.get(header::HOST).and_then(|h| h.to_str().ok()));
    match (origin.to_str(), own) {
        (Ok(origin), Some(own)) => host(origin) == host(own),
        _ => false,
    }
}

/// Whether the page's scheme is the one the proxy reports; without `X-Forwarded-Proto` the
/// Zentrale cannot know, and any scheme passes.
fn same_scheme(origin: &str, headers: &HeaderMap) -> bool {
    let Some(https) = forwarded_https(headers) else {
        return true;
    };
    let page = if https { "https" } else { "http" };
    origin
        .split_once("://")
        .is_some_and(|(scheme, _)| scheme.eq_ignore_ascii_case(page))
}

/// Ob der Browser den Proxy über TLS erreicht; `None`, wenn kein Proxy es sagt. Für einen
/// WebSocket nennt Traefik `wss` und `ws` (pkg/middlewares/forwardedheaders/forwarded_header.go).
pub(super) fn forwarded_https(headers: &HeaderMap) -> Option<bool> {
    let proto = forwarded(headers, "x-forwarded-proto")?;
    Some(
        ["https", "wss"]
            .iter()
            .any(|tls| proto.eq_ignore_ascii_case(tls)),
    )
}

/// Der erste Eintrag eines `X-Forwarded-*`: Hinter mehreren Proxys steht vorn, was der äußerste
/// gesehen hat.
fn forwarded<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    let value = headers.get(name)?.to_str().ok()?;
    value.split(',').next().map(str::trim)
}

#[cfg(test)]
mod tests {
    use axum::http::HeaderValue;

    use super::*;

    fn headers(pairs: &[(&'static str, &'static str)]) -> HeaderMap {
        pairs
            .iter()
            .map(|(name, value)| {
                (
                    header::HeaderName::from_static(name),
                    HeaderValue::from_static(value),
                )
            })
            .collect()
    }

    #[test]
    fn only_pages_of_the_same_host_may_call() {
        assert!(same_origin(&headers(&[("host", "sync.example.org")])));
        assert!(same_origin(&headers(&[
            ("host", "sync.example.org:8080"),
            ("origin", "https://sync.example.org"),
        ])));
        assert!(same_origin(&headers(&[
            ("host", "127.0.0.1:8080"),
            ("x-forwarded-host", "sync.example.org"),
            ("origin", "https://sync.example.org"),
        ])));
        assert!(!same_origin(&headers(&[
            ("host", "sync.example.org"),
            ("origin", "https://evil.example"),
        ])));
        // Dieselbe Site, ein anderer Host: SameSite=Strict schickt das Cookie trotzdem mit.
        assert!(!same_origin(&headers(&[
            ("host", "sync.example.org"),
            ("origin", "https://notes.example.org"),
        ])));
        assert!(!same_origin(&headers(&[(
            "origin",
            "https://evil.example"
        )])));
    }

    /// Angriff: Wer das Netz mitliest und verändert, liefert unter http://sync.example.org eine
    /// eigene Seite aus (ohne HSTS). Sie öffnet wss://sync.example.org/api/ws; das Cookie ist
    /// `Secure` und geht trotzdem mit, wo der Browser Schemata nicht trennt (Firefox). Die Seite
    /// hat eine andere Herkunft als die Oberfläche hinter HTTPS und muss abgewiesen werden.
    #[test]
    fn angriff_eine_seite_ueber_http_ist_nicht_dieselbe_herkunft_wie_https() {
        assert!(!same_origin(&headers(&[
            ("host", "127.0.0.1:8080"),
            ("x-forwarded-host", "sync.example.org"),
            ("x-forwarded-proto", "https"),
            ("origin", "http://sync.example.org"),
        ])));
        // Dasselbe Schema wie der Proxy, auch in seiner Liste über mehrere Proxys, passt.
        assert!(same_origin(&headers(&[
            ("host", "127.0.0.1:8080"),
            ("x-forwarded-host", "sync.example.org"),
            ("x-forwarded-proto", "https, http"),
            ("origin", "https://sync.example.org"),
        ])));
    }

    /// Traefik setzt bei einem WebSocket-Handshake `wss` und `ws` statt `https` und `http`
    /// (`pkg/middlewares/forwardedheaders/forwarded_header.go`).
    #[test]
    fn a_proxy_may_name_the_scheme_of_the_websocket() {
        let behind = |proto: &'static str, origin: &'static str| {
            same_origin(&headers(&[
                ("host", "127.0.0.1:8080"),
                ("x-forwarded-host", "sync.example.org"),
                ("x-forwarded-proto", proto),
                ("origin", origin),
            ]))
        };
        assert!(behind("wss", "https://sync.example.org"));
        assert!(behind("ws", "http://sync.example.org"));
        assert!(!behind("wss", "http://sync.example.org"));
        assert!(!behind("ws", "https://sync.example.org"));
    }

    #[test]
    fn behind_two_proxies_the_first_named_host_counts() {
        let behind = |hosts: &'static str| {
            same_origin(&headers(&[
                ("host", "127.0.0.1:8080"),
                ("x-forwarded-host", hosts),
                ("origin", "https://sync.example.org"),
            ]))
        };
        assert!(behind("sync.example.org, sync.example.org"));
        assert!(behind("sync.example.org, inner.example"));
        assert!(!behind("inner.example, sync.example.org"));
    }
}
