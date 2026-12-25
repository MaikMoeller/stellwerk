//! An MCP server (https://modelcontextprotocol.io) at `/mcp`, so an assistant such as Claude
//! Code can steer Stellwerk: "sync Game of Thrones from the NAS to my laptop". Streamable HTTP
//! without streams: each POST carries one JSON-RPC message and gets one JSON answer; there are
//! no sessions and no server-sent events. It speaks protocol 2026-07-28 ([`modern`], without a
//! handshake) and, for older clients, 2025-11-25 down to 2024-11-05 ([`rpc`], with
//! `initialize`). Only API tokens get in, with the tools their scope allows.

mod activity;
mod describe;
mod modern;
mod rpc;
mod schemas;
mod tools;
mod views;

pub(crate) use describe::human_bytes;

use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::from_fn;
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use serde_json::{Value, json};

use self::rpc::{INVALID_PARAMS, Incoming, METHOD_NOT_FOUND};
use self::tools::CallError;
use crate::api::access::api_token;
use crate::api::origin::same_origin;
use crate::api::run_whole;
use crate::app::App;
use crate::audit::By;
use crate::store::ApiToken;

pub const MCP_PATH: &str = "/mcp";

pub fn router() -> Router<App> {
    Router::new()
        .route(MCP_PATH, post(message).get(no_stream).delete(no_stream))
        .layer(from_fn(run_whole))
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
    let token = match api_token(&app, &headers).await {
        Ok(token) => token,
        Err(err) => return refuse(err.status, &err.message),
    };
    match rpc::parse(&body) {
        Err(answer) => (StatusCode::BAD_REQUEST, Json(answer)).into_response(),
        Ok(Incoming::Notification | Incoming::Response) => StatusCode::ACCEPTED.into_response(),
        Ok(Incoming::Request { id, method, params }) if modern::is_modern(&headers, &params) => {
            if let Err(refusal) = modern::check(&headers, &id, &method, &params) {
                return (refusal.status, Json(refusal.answer)).into_response();
            }
            modern_answer(&app, token, id, &method, params).await
        }
        Ok(Incoming::Request { id, method, params }) => {
            legacy_answer(&app, token, id, &method, params).await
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
    token: ApiToken,
    id: Value,
    method: &str,
    params: Value,
) -> Response {
    let answer = match method {
        "initialize" => Ok(rpc::initialize(&params, tools::INSTRUCTIONS)),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(tools::list(token.scope)),
        "tools/call" => call(app, token, &params).await,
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
    token: ApiToken,
    id: Value,
    method: &str,
    params: Value,
) -> Response {
    let answer = match method {
        "server/discover" => Ok(modern::discover(tools::INSTRUCTIONS)),
        "tools/list" => Ok(modern::cacheable(tools::list(token.scope))),
        "tools/call" => call(app, token, &params).await,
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

async fn call(app: &App, token: ApiToken, params: &Value) -> Answer {
    let Some(name) = params.get("name").and_then(Value::as_str) else {
        return Err((INVALID_PARAMS, "tools/call needs a name".into()));
    };
    let args = params.get("arguments").cloned().unwrap_or(Value::Null);
    tracing::info!(tool = name, "MCP tool call");
    match tools::call(app, token.scope, &By(Some(token.name)), name, args).await {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_results_carry_text_and_say_whether_they_failed() {
        let failed = tool_result("the device is offline", true);
        assert_eq!(failed["isError"], true);
        assert_eq!(failed["content"][0]["type"], "text");
        assert_eq!(failed["content"][0]["text"], "the device is offline");
    }
}
