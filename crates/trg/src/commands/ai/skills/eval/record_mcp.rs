mod constants;
use constants::REFUSED;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::time::Duration;

use clap::Args;
use serde::Serialize;
use serde_json::Value;

use opentelemetry_semantic_conventions::attribute::ERROR_TYPE;
use tracing::field::Empty;

use crate::agentskills::grading::telemetry::record_error;
use crate::agentskills::mcp_recording::{write_recorded_mock, RealMcpServerSession};
use crate::agentskills::mocks::{ServerName, ToolName};
use crate::agentskills::real_mcp_server::{admit_real_server, RealServerCommand, RealServerTrust};
use crate::exit_code::ExitCode;
use crate::fs::FileSystem;
use crate::output::OutputFormat;
use crate::telemetry::semconv::generated::attributes::GEN_AI_TOOL_NAME;

use super::print_json;

/// One `--call TOOL=JSON` flag: the tool to call, and the call's input as a JSON object.
#[derive(Debug, Clone)]
pub struct RecordedCallSpec {
    pub tool: ToolName,
    pub input: Value,
}

impl FromStr for RecordedCallSpec {
    type Err = String;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        let (tool, json) = raw.split_once('=').ok_or_else(|| {
            format!("`{raw}` is not TOOL=JSON: expected a tool name, then `=`, then a JSON call input")
        })?;
        if tool.is_empty() {
            return Err(format!("`{raw}` has no tool name before `=`"));
        }
        let input: Value =
            serde_json::from_str(json).map_err(|e| format!("`{raw}`: call input is not valid JSON: {e}"))?;
        if !input.is_object() {
            return Err(format!(
                "`{raw}`: call input must be a JSON object, since it becomes `tools/call`'s `arguments`"
            ));
        }
        Ok(Self {
            tool: ToolName::from(tool),
            input,
        })
    }
}

#[path = "record_mcp_types/__type_1_recordmcpargs.rs"]
mod __type_1_recordmcpargs;
pub use self::__type_1_recordmcpargs::RecordMcpArgs;

/// Rejects an empty `--server` or `--command`, a `--server` or `--call` tool name that is
/// not a single path component, or a repeated `--call` tool name, before anything is
/// spawned. `--server`, `--command` and a call's tool name are plain `String`/`ToolName`
/// values rather than a path-shaped value object, so nothing else in the type system stops
/// an empty, absolute, or `..`-carrying one from reaching `ServerName::from` /
/// `ToolName::from` (both infallible) and then `mocks_dir.join(server).join(format!("{tool}
/// .md"))`: `Path::join` with an absolute argument replaces the whole path instead of
/// extending it, and `..` walks back out of it, so either can write a mock file outside the
/// documented `<mocks-dir>/<server>/<tool>.md` layout. A repeated tool name would instead
/// have the second call's mock file silently overwrite the first's, while the summary still
/// reports both as recorded.
fn validate_flags(server: &str, command: &str, calls: &[RecordedCallSpec]) -> Result<(), String> {
    if server.is_empty() {
        return Err("--server must not be empty".to_string());
    }
    if command.is_empty() {
        return Err("--command must not be empty".to_string());
    }
    validate_path_component("--server", server)?;

    let mut seen_tools = std::collections::BTreeSet::new();
    for call in calls {
        let tool = call.tool.as_str();
        validate_path_component("--call tool name", tool)?;
        if !seen_tools.insert(tool) {
            return Err(format!(
                "--call tool `{tool}` is repeated: each tool can only be recorded once per invocation, since its \
                 mock file would otherwise be overwritten"
            ));
        }
    }
    Ok(())
}

fn validate_path_component(flag: &str, value: &str) -> Result<(), String> {
    if Path::new(value).is_absolute() || value.contains('/') || value == "." || value == ".." {
        return Err(format!(
            "{flag} `{value}` must be a single path component, not a path: it becomes part of \
             <mocks-dir>/<server>/<tool>.md"
        ));
    }
    Ok(())
}

#[derive(Debug, Serialize)]
struct RecordedCallSummary {
    tool: String,
    path: String,
    is_error: bool,
}

#[derive(Debug, Serialize)]
struct RecordMcpOutput {
    server: String,
    command: String,
    mocks_dir: String,
    recorded: Vec<RecordedCallSummary>,
}

#[cfg(test)]
#[path = "record_mcp_tests.rs"]
mod tests;
