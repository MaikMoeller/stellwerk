use axum::http::HeaderValue;
use axum::http::header::HeaderName;

use super::*;

fn headers(pairs: &[(&str, &str)]) -> HeaderMap {
    pairs
        .iter()
        .map(|(name, value)| {
            (
                HeaderName::from_bytes(name.as_bytes()).unwrap(),
                HeaderValue::from_str(value).unwrap(),
            )
        })
        .collect()
}

fn params(version: &str, extra: Value) -> Value {
    let mut params = json!({
        "_meta": {
            VERSION: version,
            CLIENT_CAPABILITIES: {},
            "io.modelcontextprotocol/clientInfo": { "name": "test", "version": "1" },
        },
    });
    if let (Some(params), Value::Object(extra)) = (params.as_object_mut(), extra) {
        params.extend(extra);
    }
    params
}

fn call_headers(name: &str) -> HeaderMap {
    headers(&[
        ("MCP-Protocol-Version", "2026-07-28"),
        ("Mcp-Method", "tools/call"),
        ("Mcp-Name", name),
    ])
}

fn code(refusal: &Refusal) -> i64 {
    refusal.answer["error"]["code"].as_i64().unwrap()
}

#[test]
fn tells_modern_requests_from_legacy_ones() {
    let modern = params("2026-07-28", json!({}));
    assert!(is_modern(&HeaderMap::new(), &modern));
    let header_only = headers(&[("MCP-Protocol-Version", "2026-07-28")]);
    assert!(is_modern(&header_only, &json!({})));
    let legacy = headers(&[("MCP-Protocol-Version", "2025-11-25")]);
    assert!(!is_modern(&legacy, &json!({ "name": "list_devices" })));
    // Before 2025-06-18 a client sent no version header at all.
    assert!(!is_modern(
        &HeaderMap::new(),
        &json!({ "protocolVersion": "2025-03-26" })
    ));
}

#[test]
fn a_request_with_matching_headers_passes() {
    let params = params("2026-07-28", json!({ "name": "list_devices" }));
    assert_eq!(
        check(
            &call_headers("list_devices"),
            &json!(1),
            "tools/call",
            &params
        ),
        Ok(())
    );
    let list = headers(&[
        ("MCP-Protocol-Version", "2026-07-28"),
        ("Mcp-Method", "tools/list"),
    ]);
    assert_eq!(check(&list, &json!(2), "tools/list", &params), Ok(()));
}

#[test]
fn headers_that_differ_from_the_body_are_refused() {
    let params = params("2026-07-28", json!({ "name": "apply_shares" }));
    // A proxy that allows only reading tools by the header must not let apply_shares through.
    let refusal = check(
        &call_headers("list_devices"),
        &json!(7),
        "tools/call",
        &params,
    )
    .unwrap_err();
    assert_eq!(refusal.status, StatusCode::BAD_REQUEST);
    assert_eq!(code(&refusal), HEADER_MISMATCH);
    assert_eq!(refusal.answer["id"], 7);
    let no_method = headers(&[
        ("MCP-Protocol-Version", "2026-07-28"),
        ("Mcp-Name", "apply_shares"),
    ]);
    assert_eq!(
        code(&check(&no_method, &json!(1), "tools/call", &params).unwrap_err()),
        HEADER_MISMATCH
    );
    let no_version = headers(&[("Mcp-Method", "tools/call"), ("Mcp-Name", "apply_shares")]);
    assert_eq!(
        code(&check(&no_version, &json!(1), "tools/call", &params).unwrap_err()),
        HEADER_MISMATCH
    );
}

#[test]
fn a_tool_name_outside_ascii_comes_base64_encoded() {
    let params = params("2026-07-28", json!({ "name": "größe" }));
    let encoded = format!("=?base64?{}?=", BASE64.encode("größe"));
    assert_eq!(
        check(&call_headers(&encoded), &json!(1), "tools/call", &params),
        Ok(())
    );
    let broken = check(
        &call_headers("=?base64?!!?="),
        &json!(1),
        "tools/call",
        &params,
    );
    assert_eq!(code(&broken.unwrap_err()), HEADER_MISMATCH);
}

#[test]
fn an_unknown_version_gets_the_versions_this_server_speaks() {
    let params = params("2027-01-01", json!({}));
    let headers = headers(&[
        ("MCP-Protocol-Version", "2027-01-01"),
        ("Mcp-Method", "tools/list"),
    ]);
    let refusal = check(&headers, &json!(1), "tools/list", &params).unwrap_err();
    assert_eq!(refusal.status, StatusCode::BAD_REQUEST);
    assert_eq!(code(&refusal), UNSUPPORTED_PROTOCOL_VERSION);
    let data = &refusal.answer["error"]["data"];
    assert_eq!(data["supported"], json!(["2026-07-28"]));
    assert_eq!(data["requested"], "2027-01-01");
}

#[test]
fn meta_without_version_or_capabilities_is_invalid() {
    let headers = headers(&[
        ("MCP-Protocol-Version", "2026-07-28"),
        ("Mcp-Method", "tools/list"),
    ]);
    let without = json!({ "_meta": { VERSION: "2026-07-28" } });
    let refusal = check(&headers, &json!(1), "tools/list", &without).unwrap_err();
    assert_eq!(refusal.status, StatusCode::BAD_REQUEST);
    assert_eq!(code(&refusal), INVALID_PARAMS);
}

#[test]
fn results_say_they_are_complete_and_who_answered() {
    let result = complete(cacheable(json!({ "tools": [] })));
    assert_eq!(result["resultType"], "complete");
    assert_eq!(result["_meta"][SERVER_INFO]["name"], "stellwerk");
    assert_eq!(result["cacheScope"], "private");
    assert_eq!(result["ttlMs"], CACHE_MS);
    let discovered = discover("hi");
    assert_eq!(discovered["supportedVersions"], json!(MODERN_VERSIONS));
    assert_eq!(discovered["capabilities"], json!({ "tools": {} }));
    assert_eq!(discovered["cacheScope"], "public");
    assert_eq!(discovered["instructions"], "hi");
}
