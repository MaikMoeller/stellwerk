//! MCP 2026-07-28 and later ("modern"): no `initialize` handshake. Every request carries its
//! protocol version and the client's capabilities in `params._meta`, and over HTTP mirrors
//! version, method and tool name in headers; every result says `resultType`. Older clients
//! ("legacy") keep `initialize` ([`super::rpc`]); a request is modern when it says so in
//! `_meta` or in its `MCP-Protocol-Version` header.
//!
//! Sources, in the specification repository (modelcontextprotocol/modelcontextprotocol),
//! `docs/specification/2026-07-28/`: `basic/versioning.mdx` (negotiation, dual-era servers),
//! `basic/index.mdx` (`_meta` fields, error codes), `basic/transports/streamable-http.mdx`
//! (headers, server validation, status codes), `server/discover.mdx`,
//! `server/utilities/caching.mdx`.

use axum::http::{HeaderMap, StatusCode};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use serde_json::{Map, Value, json};

use super::rpc::{self, INVALID_PARAMS, PROTOCOL_VERSIONS};

/// The modern versions this server speaks, newest first.
pub const MODERN_VERSIONS: [&str; 1] = ["2026-07-28"];

pub const HEADER_MISMATCH: i64 = -32020;
pub const UNSUPPORTED_PROTOCOL_VERSION: i64 = -32022;

const VERSION: &str = "io.modelcontextprotocol/protocolVersion";
const CLIENT_CAPABILITIES: &str = "io.modelcontextprotocol/clientCapabilities";
const SERVER_INFO: &str = "io.modelcontextprotocol/serverInfo";

const VERSION_HEADER: &str = "mcp-protocol-version";
const METHOD_HEADER: &str = "mcp-method";
const NAME_HEADER: &str = "mcp-name";

/// How long a client may keep `server/discover` and `tools/list`: both change only with a new
/// version of Stellwerk.
const CACHE_MS: u64 = 3_600_000;

/// The request speaks the modern protocol: `_meta` names a version, or the header names one
/// that no legacy client sends. A legacy client sends a legacy version or, before 2025-06-18,
/// no header at all.
pub fn is_modern(headers: &HeaderMap, params: &Value) -> bool {
    if meta(params).is_some_and(|meta| meta.contains_key(VERSION)) {
        return true;
    }
    header(headers, VERSION_HEADER).is_some_and(|version| !PROTOCOL_VERSIONS.contains(&version))
}

/// Why a modern request is turned away before it runs.
#[derive(Debug, Clone, PartialEq)]
pub struct Refusal {
    pub status: StatusCode,
    /// The JSON-RPC error answer.
    pub answer: Value,
}

/// Checks a modern request: the `_meta` fields every request needs, the version, and that the
/// headers say what the body says (streamable-http.mdx, "Server Validation"), so that a proxy
/// routing on the headers and this server acting on the body agree.
pub fn check(headers: &HeaderMap, id: &Value, method: &str, params: &Value) -> Result<(), Refusal> {
    let refuse = |code, message: String, data: Option<Value>| Refusal {
        status: StatusCode::BAD_REQUEST,
        answer: rpc::failure_with(id.clone(), code, &message, data),
    };
    let meta = meta(params);
    let version = meta
        .and_then(|meta| meta.get(VERSION))
        .and_then(Value::as_str);
    let capabilities = meta.and_then(|meta| meta.get(CLIENT_CAPABILITIES));
    let (Some(version), Some(Value::Object(_))) = (version, capabilities) else {
        let message = format!("_meta needs {VERSION} and {CLIENT_CAPABILITIES}");
        return Err(refuse(INVALID_PARAMS, message, None));
    };
    let mismatch = |name: &str| {
        let message = format!("Header mismatch: {name} is missing or differs from the body");
        refuse(HEADER_MISMATCH, message, None)
    };
    if header(headers, VERSION_HEADER) != Some(version) {
        return Err(mismatch("MCP-Protocol-Version"));
    }
    if !MODERN_VERSIONS.contains(&version) {
        let data = json!({ "supported": MODERN_VERSIONS, "requested": version });
        let message = "Unsupported protocol version".to_string();
        return Err(refuse(UNSUPPORTED_PROTOCOL_VERSION, message, Some(data)));
    }
    if header(headers, METHOD_HEADER) != Some(method) {
        return Err(mismatch("Mcp-Method"));
    }
    if method == "tools/call" {
        let name = params.get("name").and_then(Value::as_str);
        let sent = header(headers, NAME_HEADER).and_then(decode);
        if name.is_none() || sent.as_deref() != name {
            return Err(mismatch("Mcp-Name"));
        }
    }
    Ok(())
}

fn meta(params: &Value) -> Option<&Map<String, Value>> {
    params.get("_meta").and_then(Value::as_object)
}

fn header<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name).and_then(|value| value.to_str().ok())
}

/// A header value as sent: plain, or `=?base64?…?=` for one that is not plain ASCII
/// (streamable-http.mdx, "Value Encoding"); `None` if the encoding is broken.
fn decode(value: &str) -> Option<String> {
    match value
        .strip_prefix("=?base64?")
        .and_then(|rest| rest.strip_suffix("?="))
    {
        Some(encoded) => String::from_utf8(BASE64.decode(encoded).ok()?).ok(),
        None => Some(value.to_string()),
    }
}

/// The answer to `server/discover`; the same for every caller.
pub fn discover(instructions: &str) -> Value {
    json!({
        "supportedVersions": MODERN_VERSIONS,
        "capabilities": { "tools": {} },
        "instructions": instructions,
        "ttlMs": CACHE_MS,
        "cacheScope": "public",
    })
}

/// `tools/list` with caching hints: private, because the tools depend on the token's scope.
pub fn cacheable(mut result: Value) -> Value {
    result["ttlMs"] = json!(CACHE_MS);
    result["cacheScope"] = json!("private");
    result
}

/// A final result as every modern result is: `resultType` and the server's identity.
pub fn complete(mut result: Value) -> Value {
    result["resultType"] = json!("complete");
    result["_meta"] = json!({ SERVER_INFO: rpc::server_info() });
    result
}

#[cfg(test)]
#[path = "modern_tests.rs"]
mod tests;
