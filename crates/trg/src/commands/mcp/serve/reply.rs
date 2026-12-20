//! The answers the gateway gives for itself, as opposed to the ones it relays.

use axum::body::Body;
use axum::http::header::CONTENT_TYPE;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use serde_json::Value;

use super::constants::INTERNAL_ERROR;

#[derive(Serialize)]
struct RpcError<'a> {
    jsonrpc: &'static str,
    id: Option<Value>,
    error: RpcErrorBody<'a>,
}

#[derive(Serialize)]
struct RpcErrorBody<'a> {
    code: i32,
    message: &'a str,
}

/// A JSON-RPC error a host can show, carrying the id of the request it
/// answers when the body had one.
///
/// A plain HTTP error would reach the host as a transport failure with no
/// words in it; an error in the protocol's own shape is the one an editor
/// displays.
pub(super) fn rpc_error(status: StatusCode, request_body: &[u8], message: &str) -> Response {
    let id = serde_json::from_slice::<Value>(request_body)
        .ok()
        .and_then(|body| body.get("id").cloned());
    let body = RpcError {
        jsonrpc: "2.0",
        id,
        error: RpcErrorBody {
            code: INTERNAL_ERROR,
            message,
        },
    };
    json_response(status, &body)
}

pub(super) fn json_response(status: StatusCode, body: &impl Serialize) -> Response {
    match serde_json::to_vec(body) {
        Ok(bytes) => (status, [(CONTENT_TYPE, "application/json")], Body::from(bytes)).into_response(),
        Err(_) => status.into_response(),
    }
}
