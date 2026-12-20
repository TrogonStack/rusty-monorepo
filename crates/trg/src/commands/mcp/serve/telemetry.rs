//! One span per request the gateway handles.
//!
//! Records the server, the method and the MCP session, and never a header or a
//! body: the headers carry credentials and the body carries the host's tool
//! arguments.

use axum::http::{Method, StatusCode};
use opentelemetry_semantic_conventions::attribute::{ERROR_TYPE, HTTP_REQUEST_METHOD, HTTP_RESPONSE_STATUS_CODE};
use tracing::field::Empty;
use tracing::Span;

use crate::oauth::telemetry::record_error;
use crate::telemetry::semconv::generated::attributes::MCP_SESSION_ID;
use crate::telemetry::semconv::trg::MCP_SERVER_NAME;

pub(super) fn request_span(server: &str, method: &Method, session_id: Option<&str>) -> Span {
    let span = tracing::info_span!(
        "mcp gateway request",
        "otel.kind" = "server",
        "otel.status_code" = Empty,
        { MCP_SERVER_NAME } = server,
        { HTTP_REQUEST_METHOD } = method.as_str(),
        { HTTP_RESPONSE_STATUS_CODE } = Empty,
        { MCP_SESSION_ID } = Empty,
        { ERROR_TYPE } = Empty,
    );
    if let Some(id) = session_id {
        span.record(MCP_SESSION_ID, id);
    }
    span
}

pub(super) fn record_status(span: &Span, status: StatusCode) {
    span.record(HTTP_RESPONSE_STATUS_CODE, i64::from(status.as_u16()));
    if status.is_server_error() {
        span.record("otel.status_code", "ERROR");
    }
}

pub(super) fn record_failure(span: &Span, error_type: &str) {
    record_error(span, error_type);
}
