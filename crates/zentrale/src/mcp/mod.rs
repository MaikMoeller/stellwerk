//! An MCP server (https://modelcontextprotocol.io) at `/mcp`, so an assistant such as Claude
//! Code can steer Stellwerk: "sync Game of Thrones from the NAS to my laptop". Streamable HTTP
//! without streams: each POST carries one JSON-RPC message and gets one JSON answer; there are
//! no sessions and no server-sent events. It speaks protocol 2026-07-28 ([`modern`], without a
//! handshake) and, for older clients, 2025-11-25 down to 2024-11-05 ([`rpc`], with
//! `initialize`). Only API tokens get in, with the tools their scope allows.

mod activity;
mod modern;
mod rpc;
mod schemas;
mod tools;
mod views;

use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use serde_json::{Value, json};

use self::rpc::{INVALID_PARAMS, Incoming, METHOD_NOT_FOUND};
use self::tools::CallError;
use crate::api::access::token_scope;
use crate::app::App;
use crate::store::Scope;

pub const MCP_PATH: &str = "/mcp";

pub fn router() -> Router<App> {
    Router::new().route(MCP_PATH, post(message).get(no_stream).delete(no_stream))
}

/// GET would open a stream for messages from the server, DELETE end a session: this server
/// has neither.
async fn no_stream() -> StatusCode {
    StatusCode::METHOD_NOT_ALLOWED
}

async fn message(State(app): State<App>, headers: HeaderMap, body: Bytes) -> Response {
    if !same_origin(&headers) {
        return refuse(StatusCode::FORBIDDEN, "cross-origin request");
    }
    let scope = match token_scope(&app, &headers).await {
        Ok(scope) => scope,
        Err(err) => return refuse(err.status, &err.message),
    };
    match rpc::parse(&body) {
        Err(answer) => (StatusCode::BAD_REQUEST, Json(answer)).into_response(),
        Ok(Incoming::Notification | Incoming::Response) => StatusCode::ACCEPTED.into_response(),
        Ok(Incoming::Request { id, method, params }) if modern::is_modern(&headers, &params) => {
            if let Err(refusal) = modern::check(&headers, &id, &method, &params) {
                return (refusal.status, Json(refusal.answer)).into_response();
            }
            modern_answer(&app, scope, id, &method, params).await
        }
        Ok(Incoming::Request { id, method, params }) => {
            legacy_answer(&app, scope, id, &method, params).await
        }
    }
}

fn refuse(status: StatusCode, message: &str) -> Response {
    let challenge = [(header::WWW_AUTHENTICATE, "Bearer")];
    let body = Json(json!({ "error": message }));
    if status == StatusCode::UNAUTHORIZED {
        (status, challenge, body).into_response()
    } else {
        (status, body).into_response()
    }
}

/// A result, or the JSON-RPC error code and message.
type Answer = Result<Value, (i64, String)>;

fn not_found() -> Answer {
    Err((METHOD_NOT_FOUND, "method not found".into()))
}

/// Up to protocol 2025-11-25: `initialize` first, every answer with status 200.
async fn legacy_answer(
    app: &App,
    scope: Scope,
    id: Value,
    method: &str,
    params: Value,
) -> Response {
    let answer = match method {
        "initialize" => Ok(rpc::initialize(&params, tools::INSTRUCTIONS)),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(tools::list(scope)),
        "tools/call" => call(app, scope, &params).await,
        _ => not_found(),
    };
    let body = match answer {
        Ok(result) => rpc::success(id, result),
        Err((code, message)) => rpc::failure(id, code, &message),
    };
    Json(body).into_response()
}

/// From protocol 2026-07-28: no handshake and no `ping`; an unknown method is a `404`
/// (streamable-http.mdx, "Protocol Version Header").
async fn modern_answer(
    app: &App,
    scope: Scope,
    id: Value,
    method: &str,
    params: Value,
) -> Response {
    let answer = match method {
        "server/discover" => Ok(modern::discover(tools::INSTRUCTIONS)),
        "tools/list" => Ok(modern::cacheable(tools::list(scope))),
        "tools/call" => call(app, scope, &params).await,
        _ => not_found(),
    };
    match answer {
        Ok(result) => Json(rpc::success(id, modern::complete(result))).into_response(),
        Err((code, message)) => {
            let status = if code == METHOD_NOT_FOUND {
                StatusCode::NOT_FOUND
            } else {
                StatusCode::OK
            };
            (status, Json(rpc::failure(id, code, &message))).into_response()
        }
    }
}

async fn call(app: &App, scope: Scope, params: &Value) -> Answer {
    let Some(name) = params.get("name").and_then(Value::as_str) else {
        return Err((INVALID_PARAMS, "tools/call needs a name".into()));
    };
    let args = params.get("arguments").cloned().unwrap_or(Value::Null);
    tracing::info!(tool = name, "MCP tool call");
    match tools::call(app, scope, name, args).await {
        Ok(result) => Ok(tool_result(&pretty(&result), false)),
        Err(CallError::Failed(message)) => Ok(tool_result(&message, true)),
        Err(CallError::Unknown(name)) => Err((INVALID_PARAMS, format!("unknown tool: {name}"))),
    }
}

fn tool_result(text: &str, is_error: bool) -> Value {
    json!({ "content": [{ "type": "text", "text": text }], "isError": is_error })
}

fn pretty(value: &Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string())
}

/// A page on another site must not call the server through the browser (MCP "Security
/// Warning" under Streamable HTTP). This does not stop DNS rebinding, where Origin and Host
/// agree; the bearer token does, since a page cannot add it. Requests without `Origin` come
/// from programs, not pages.
fn same_origin(headers: &HeaderMap) -> bool {
    let Some(origin) = headers.get(header::ORIGIN) else {
        return true;
    };
    let host = |text: &str| {
        let authority = text.split_once("://").map_or(text, |(_, rest)| rest);
        let authority = authority.split('/').next().unwrap_or_default();
        authority
            .rsplit_once(':')
            .filter(|(_, port)| port.chars().all(|c| c.is_ascii_digit()))
            .map_or(authority, |(name, _)| name)
            .to_ascii_lowercase()
    };
    let forwarded = headers
        .get("x-forwarded-host")
        .or(headers.get(header::HOST));
    match (origin.to_str(), forwarded.and_then(|h| h.to_str().ok())) {
        (Ok(origin), Some(own)) => host(origin) == host(own),
        _ => false,
    }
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
        assert!(!same_origin(&headers(&[(
            "origin",
            "https://evil.example"
        )])));
    }

    #[test]
    fn tool_results_carry_text_and_say_whether_they_failed() {
        let failed = tool_result("the device is offline", true);
        assert_eq!(failed["isError"], true);
        assert_eq!(failed["content"][0]["type"], "text");
        assert_eq!(failed["content"][0]["text"], "the device is offline");
    }
}
