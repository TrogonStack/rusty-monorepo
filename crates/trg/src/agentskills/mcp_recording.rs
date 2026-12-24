//! Turning "I do not know what this server answers" into a checked-in `fixed` mock.
//!
//! This starts the declared real server under `real_mcp_server`'s trust gate, speaks the
//! same JSON-RPC-over-stdio handshake `commands/ai/skills/eval/mock_server.rs` answers on
//! the other end, and writes each tool's answer out as an ordinary mock file: the same
//! `type: fixed` shape, with the same `gray_matter` YAML frontmatter, that `mocks::
//! parse_mock_file` already reads. Nothing here adds a field the parser does not know, and
//! nothing here is a new `MockType`; a recording is indistinguishable, once written, from a
//! mock an author typed by hand.
//!
//! The transport is hand-rolled rather than built on `rmcp`, for the same reason
//! `mock_server.rs` hand-rolls its side of the same handshake: `rmcp` is in this workspace
//! only with its client-role, HTTP/stdio-bridge features enabled, not a child-process
//! transport, and bending it into one would cost more than three JSON-RPC methods are worth.

mod constants;
use constants::TIMEOUT_KILLED;
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::Value;

use super::grading::telemetry::record_error;
use super::grading::telemetry::CliSpan;
use super::mocks::{ExpectConstraint, ExpectPath, JsonTypeName, ServerName, ToolName};
use super::real_mcp_server::RealServerCommand;
use super::runner::group::{self, ProcessGroupGuard};
use crate::telemetry::ContentCapture;
use opentelemetry_semantic_conventions::attribute::ERROR_TYPE;
use telemetry::{McpRequest, McpRequestSpan, PROTOCOL_VERSION};
use tracing::field::Empty;

mod telemetry;

#[derive(Serialize)]
struct RpcRequest<P> {
    jsonrpc: &'static str,
    id: i64,
    method: &'static str,
    params: P,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct InitializeParams {
    protocol_version: &'static str,
    capabilities: BTreeMap<String, Value>,
    client_info: ClientInfo,
}

#[derive(Serialize)]
struct ClientInfo {
    name: &'static str,
    version: &'static str,
}

#[derive(Serialize)]
struct InitializedNotification {
    jsonrpc: &'static str,
    method: &'static str,
}

#[derive(Serialize)]
struct ToolCallParams<'a> {
    name: &'a str,
    arguments: &'a Value,
}

#[derive(Serialize)]
struct RpcSuccess {
    jsonrpc: &'static str,
    id: Value,
    result: BTreeMap<String, Value>,
}

#[derive(Serialize)]
struct RpcError {
    jsonrpc: &'static str,
    id: Value,
    error: RpcErrorDetails,
}

#[derive(Serialize)]
struct RpcErrorDetails {
    code: i64,
    message: &'static str,
}

#[derive(Debug, thiserror::Error)]
pub enum RecordingError {
    #[error("could not start '{command}': {source}")]
    Spawn { command: String, source: io::Error },
    #[error("'{command}' exited before answering {method}")]
    ServerExited { command: String, method: String },
    #[error("'{command}' did not answer {method} within {timeout_secs}s")]
    Timeout {
        command: String,
        method: String,
        timeout_secs: u64,
    },
    #[error("writing to '{command}' failed: {source}")]
    Write { command: String, source: io::Error },
    #[error("waiting for '{command}' to exit failed: {source}")]
    Wait { command: String, source: io::Error },
    #[error("'{command}' answered {method} with a JSON-RPC error {code}: {message}")]
    ServerError {
        command: String,
        method: String,
        code: i64,
        message: String,
    },
    #[error("could not write mock file at {}: {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
    #[error(
        "{tool}: the recorded answer contains `{sequence}`, which {expands_via} on replay; rerun once the \
         server stops returning that sequence, or write this mock by hand instead of recording it"
    )]
    UnrepresentablePlaceholder {
        tool: ToolName,
        sequence: &'static str,
        expands_via: &'static str,
    },
}

/// Which literal placeholder prefixes a recorded answer cannot safely contain depends on
/// which surface `resolve_call` puts the text on. `{{input.` is unsafe either way:
/// `substitute_input_placeholders` runs over whichever text answered the call, body or
/// `error:`. `{{file:` is unsafe only in the body: `parse_mock_file` runs
/// `resolve_file_references` over `MockDeclaration.body`, but reads `error:` straight out of
/// the frontmatter and never passes it through that function, so a recorded error is free to
/// contain `{{file:` and still replay verbatim. The mock format has no escape syntax for
/// either, so an answer that contains one on the surface that expands it cannot be written
/// as a `fixed` mock at all.
fn reject_unrepresentable_placeholder(tool: &ToolName, answer: &RecordedToolAnswer) -> Result<(), RecordingError> {
    if !answer.is_error && answer.text.contains("{{file:") {
        return Err(RecordingError::UnrepresentablePlaceholder {
            tool: tool.clone(),
            sequence: "{{file:",
            expands_via: "`resolve_file_references` expands it in the mock body",
        });
    }
    if answer.text.contains("{{input.") {
        return Err(RecordingError::UnrepresentablePlaceholder {
            tool: tool.clone(),
            sequence: "{{input.",
            expands_via: "`substitute_input_placeholders` expands it",
        });
    }
    Ok(())
}

#[path = "mcp_recording_types/__type_1_realmcpserversession.rs"]
mod __type_1_realmcpserversession;
pub use self::__type_1_realmcpserversession::RealMcpServerSession;

#[path = "mcp_recording_types/__type_2_recordedtoolanswer.rs"]
mod __type_2_recordedtoolanswer;
pub use self::__type_2_recordedtoolanswer::RecordedToolAnswer;

/// Every `expect` constraint `derive_expect` can write, from a call's own input: the shape
/// of each leaf, not its value. A recorded call is a sample of one, so pinning the exact
/// value it happened to carry would fail the very next call that varies it; pinning the
/// JSON type it must still hold is the constraint a single recording can honestly support.
///
/// Object values get an `object` constraint of their own and are also flattened into dotted
/// paths so each nested field gets its own constraint too, the same way a hand-written
/// `expect: repo: object` plus `expect: repo.owner: string` would; arrays are left as leaf
/// `array` constraints rather than descended into, since an element's own path has no stable
/// name to hang a constraint on. A `null` leaf is skipped rather than constrained: nothing in
/// `ExpectConstraint` represents "was null", and emitting a type constraint for it would fail
/// the very next call whose value at that path legitimately is `null`.
///
/// A key containing a `.`, at any nesting depth, is skipped rather than flattened: `ExpectPath`
/// has no escaping, so the dotted path a literal `.` in a key would produce is indistinguishable
/// from the nested-object path the same characters would build, and `lookup_path` would resolve
/// it as the latter. Skipping the field leaves it unconstrained rather than writing a constraint
/// that can never match its own recording.
pub fn derive_expect(input: &Value) -> BTreeMap<ExpectPath, ExpectConstraint> {
    let mut expect = BTreeMap::new();
    if let Value::Object(map) = input {
        collect_expect(map, "", &mut expect);
    }
    expect
}

fn collect_expect(
    map: &serde_json::Map<String, Value>,
    prefix: &str,
    out: &mut BTreeMap<ExpectPath, ExpectConstraint>,
) {
    for (key, value) in map {
        if key.contains('.') {
            continue;
        }
        let path = if prefix.is_empty() {
            key.clone()
        } else {
            format!("{prefix}.{key}")
        };
        match value {
            Value::Null => {}
            Value::Object(nested) => {
                insert_type(out, path.clone(), JsonTypeName::Object);
                collect_expect(nested, &path, out);
            }
            Value::String(_) => insert_type(out, path, JsonTypeName::String),
            Value::Number(_) => insert_type(out, path, JsonTypeName::Number),
            Value::Bool(_) => insert_type(out, path, JsonTypeName::Boolean),
            Value::Array(_) => insert_type(out, path, JsonTypeName::Array),
        }
    }
}

fn insert_type(out: &mut BTreeMap<ExpectPath, ExpectConstraint>, path: String, type_name: JsonTypeName) {
    out.insert(
        ExpectPath::from(path.as_str()),
        ExpectConstraint::TypeName { type_name },
    );
}

fn type_name_label(type_name: JsonTypeName) -> &'static str {
    match type_name {
        JsonTypeName::String => "string",
        JsonTypeName::Number => "number",
        JsonTypeName::Boolean => "boolean",
        JsonTypeName::Object => "object",
        JsonTypeName::Array => "array",
    }
}

/// Write one recorded call as a `<mocks-dir>/<server>/<tool>.md` mock file, in the same
/// frontmatter-plus-body shape `parse_mock_file` reads for a hand-written one.
///
/// The frontmatter is built directly rather than through a YAML serializer (none is in this
/// workspace; `gray_matter` only parses YAML, it does not write it): every `expect` value it
/// carries is one of the five fixed `JsonTypeName` labels, which need no quoting; every
/// `expect` key and the `error` string are field names and text taken verbatim from the
/// server's own answer, so each is rendered as a double-quoted scalar using `serde_json`'s
/// escaping, which YAML's double-quoted style reads the same way JSON does. A key is never
/// left bare: a field named, say, `0755` would otherwise round-trip through the YAML parser
/// as the integer `755`, silently renaming it.
pub fn write_recorded_mock(
    mocks_dir: &Path,
    server: &ServerName,
    tool: &ToolName,
    input: &Value,
    answer: &RecordedToolAnswer,
) -> Result<PathBuf, RecordingError> {
    reject_unrepresentable_placeholder(tool, answer)?;
    let expect = derive_expect(input);
    let rendered = render_fixed_mock(&expect, answer);

    let dir = mocks_dir.join(server.as_str());
    fs::create_dir_all(&dir).map_err(|source| RecordingError::Io {
        path: dir.clone(),
        source,
    })?;
    let path = dir.join(format!("{}.md", tool.as_str()));
    fs::write(&path, rendered).map_err(|source| RecordingError::Io {
        path: path.clone(),
        source,
    })?;
    Ok(path)
}

fn render_fixed_mock(expect: &BTreeMap<ExpectPath, ExpectConstraint>, answer: &RecordedToolAnswer) -> String {
    let mut out = String::from("---\ntype: fixed\n");
    if !expect.is_empty() {
        out.push_str("expect:\n");
        for (path, constraint) in expect {
            let label = match constraint {
                ExpectConstraint::TypeName { type_name } => type_name_label(*type_name),
                _ => "string",
            };
            out.push_str("  ");
            out.push_str(&yaml_quoted(path.as_str()));
            out.push_str(": ");
            out.push_str(label);
            out.push('\n');
        }
    }
    if answer.is_error {
        out.push_str("error: ");
        out.push_str(&yaml_quoted(&answer.text));
        out.push('\n');
    }
    out.push_str("---\n");
    if !answer.is_error {
        out.push_str(&answer.text);
    }
    out
}

fn yaml_quoted(raw: &str) -> String {
    serde_json::to_string(raw).expect("a string always serializes to a JSON string")
}

#[cfg(test)]
mod tests;
