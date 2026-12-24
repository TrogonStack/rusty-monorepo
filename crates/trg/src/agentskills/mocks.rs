//! MCP mock declarations: a suite tells trg what a tool call should answer with instead of
//! reaching a real MCP server, so a case can exercise a skill's MCP-calling behaviour
//! without a network dependency or a live account.
//!
//! Only `type: fixed` mocks are implemented here. Record/replay and `type: agent` mocks are
//! a different feature with a different failure mode and are deliberately left unsupported,
//! with a named error rather than a silent fallback.

use std::io::Write as _;
use std::os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _};
mod constants;
pub use constants::MOCK_CALLS_LOG_NAME;
use constants::{
    MATERIALIZED_MOCKS_DIR_NAME, MCP_CONFIG_FILE_NAME, MCP_CONFIG_TOML_FILE_NAME, MCP_LAUNCH_DIR_NAME, MOCKS_DIR_NAME,
};
use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use gray_matter::engine::YAML;
use gray_matter::{Matter, Pod};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::evals::EvalDirName;
use super::graders::RegexPattern;
use super::hex_encode;
use super::redact::is_secret_env_key;
use super::runner::forwarding::is_exporter_header_var;
use super::runner::TelemetryForwarding;

#[derive(Debug, thiserror::Error)]
pub enum MocksError {
    #[error("{path}: {source}")]
    Io { path: PathBuf, source: std::io::Error },
    #[error("{path}: mock declaration has no frontmatter")]
    MissingFrontmatter { path: PathBuf },
    #[error("{path}: {source}")]
    InvalidFrontmatter { path: PathBuf, source: gray_matter::Error },
    #[error("{path}: mock type `{found}` is not yet supported; only `fixed` mocks are implemented")]
    UnsupportedMockType { path: PathBuf, found: String },
    #[error("{path}: expect path `{expect_path}` has a constraint shape that is not supported")]
    UnsupportedConstraintShape {
        path: PathBuf,
        expect_path: String,
        source: Option<gray_matter::Error>,
    },
    #[error("{path}: expect path `{expect_path}` declares `/{pattern}/`, which is not a valid regex: {source}")]
    InvalidExpectRegex {
        path: PathBuf,
        expect_path: String,
        pattern: String,
        source: regex::Error,
    },
    #[error("the mock server must be spawned by an absolute path, but `{path}` is relative")]
    RelativeMockServerBinary { path: PathBuf },
    #[error("the materialized mcp config cannot be handed to a harness: {detail}")]
    UnmaterializableConfig { detail: String },
    #[error("could not locate the running trg binary: {source}")]
    UnlocatableBinary { source: std::io::Error },
    #[error("{path}: `{{{{file:{reference}}}}}` does not resolve to a file")]
    FileReferenceNotFound {
        path: PathBuf,
        reference: String,
        source: std::io::Error,
    },
    #[error(transparent)]
    UnresolvedInputPlaceholder(#[from] UnresolvedInputPlaceholderError),
}

#[path = "mocks_types/__type_1_unresolvedinputplaceholdererror.rs"]
mod __type_1_unresolvedinputplaceholdererror;
pub use self::__type_1_unresolvedinputplaceholdererror::UnresolvedInputPlaceholderError;

#[path = "mocks_types/__type_2_servername.rs"]
mod __type_2_servername;
pub use self::__type_2_servername::ServerName;

#[path = "mocks_types/__type_3_toolname.rs"]
mod __type_3_toolname;
pub use self::__type_3_toolname::ToolName;

#[path = "mocks_types/__type_4_mocktype.rs"]
mod __type_4_mocktype;
pub use self::__type_4_mocktype::MockType;

#[path = "mocks_types/__type_5_jsontypename.rs"]
mod __type_5_jsontypename;
pub use self::__type_5_jsontypename::JsonTypeName;

#[path = "mocks_types/__type_6_expectpath.rs"]
mod __type_6_expectpath;
pub use self::__type_6_expectpath::ExpectPath;

#[path = "mocks_types/__type_7_expectconstraint.rs"]
mod __type_7_expectconstraint;
pub use self::__type_7_expectconstraint::ExpectConstraint;

fn value_as_text(value: &serde_json::Value) -> Option<String> {
    match value {
        serde_json::Value::String(s) => Some(s.clone()),
        serde_json::Value::Number(n) => Some(n.to_string()),
        serde_json::Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

#[path = "mocks_types/__type_8_mockdeclaration.rs"]
mod __type_8_mockdeclaration;
pub use self::__type_8_mockdeclaration::MockDeclaration;

fn lookup_path<'a>(value: &'a serde_json::Value, path: &ExpectPath) -> Option<&'a serde_json::Value> {
    let mut current = value;
    for segment in path.segments() {
        current = current.as_object()?.get(segment)?;
    }
    Some(current)
}

#[path = "mocks_types/__type_9_mockviolation.rs"]
mod __type_9_mockviolation;
pub use self::__type_9_mockviolation::MockViolation;

#[path = "mocks_types/__type_10_mockset.rs"]
mod __type_10_mockset;
pub use self::__type_10_mockset::MockSet;

/// Resolve the mock set declared for an eval case: suite-level mocks at
/// `evals/mocks/<server>/<tool>.md`, overridden file-by-file by any case-scoped mocks at
/// `evals/<eval_id>/mocks/<server>/<tool>.md`.
///
/// The spec this shipped from named the per-case path `evals/cases/<id>/mocks/...`, but no
/// `cases/` segment exists anywhere fixtures are resolved from (see `compute_fixture_hash`),
/// so the per-case path here matches how `EvalCase` files are actually resolved instead.
pub fn resolve_mock_set(skill_path: &Path, eval_dir: &EvalDirName, eval_id: &str) -> Result<MockSet, MocksError> {
    let suite_dir = skill_path.join(eval_dir.as_str()).join(MOCKS_DIR_NAME);
    let case_dir = skill_path.join(eval_dir.as_str()).join(eval_id).join(MOCKS_DIR_NAME);

    let mut set = MockSet::default();
    merge_mock_dir(&suite_dir, &mut set)?;
    merge_mock_dir(&case_dir, &mut set)?;
    Ok(set)
}

/// One mock server as a harness has to be told to start it: a command and its arguments.
///
/// The two harnesses that can be driven with mocks read that in two different file formats,
/// so the table is built once and rendered twice. Building it per format is how the JSON a
/// report keeps as the record of what was injected and the TOML a run actually injected
/// would be free to disagree.
#[derive(Debug, Clone, Serialize)]
struct MockServerInvocation {
    command: String,
    args: Vec<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    env: BTreeMap<String, String>,
}

#[path = "mocks_types/__type_11_mockserverenv.rs"]
mod __type_11_mockserverenv;
pub use self::__type_11_mockserverenv::MockServerEnv;

#[derive(Debug, Clone, Serialize)]
struct CodexMcpServers {
    mcp_servers: BTreeMap<String, MockServerInvocation>,
}

#[path = "mocks_types/__type_12_materializedmcpconfig.rs"]
mod __type_12_materializedmcpconfig;
pub use self::__type_12_materializedmcpconfig::MaterializedMcpConfig;

/// Materialize a resolved mock set for a run: one JSON file per declared tool, plus the
/// mock server table in both of the formats a harness reads it from, each pointing every
/// declared server at its own invocation of the hidden `mock-server` subcommand.
///
/// The subcommand is handed only the JSON this function writes; it never re-parses suite
/// markdown or re-applies a per-case override itself. That keeps the mock server process
/// unable to disagree with the very `MockSet` a run's cache key was computed from, since
/// both are reading the same already-resolved declarations rather than deriving them twice.
///
/// The table is written twice: once beside the run as the record a report keeps, and once
/// under `mcp-launch` as the copy a harness is handed, the only one that carries exporter
/// headers.
pub fn materialize_mock_set(
    mock_set: &MockSet,
    run_dir: &Path,
    trg_binary: &MockServerBinary,
    server_env: &MockServerEnv,
) -> Result<MaterializedMcpConfig, MocksError> {
    // Every path written here is resolved by someone else: the harness reads the config
    // with its working directory set to the run's workspace, and it in turn spawns the
    // mock server. A relative `--out-dir` would have all of them resolve under the
    // workspace instead of the run directory, so the paths are pinned to a root once,
    // here, rather than at each of the places that read them back.
    let run_dir = &absolute_run_dir(run_dir)?;
    let mocks_dir = run_dir.join(MATERIALIZED_MOCKS_DIR_NAME);
    let calls_path = run_dir.join(MOCK_CALLS_LOG_NAME);

    let mut servers: BTreeMap<String, MockServerInvocation> = BTreeMap::new();
    for (server, tools) in &mock_set.servers {
        let server_dir = mocks_dir.join(server.as_str());
        create_dir(&server_dir)?;
        for (tool, declaration) in tools {
            let tool_path = server_dir.join(format!("{}.json", tool.as_str()));
            let json = serde_json::to_string_pretty(declaration).expect("MockDeclaration serializes");
            write_file(&tool_path, &json)?;
        }

        servers.insert(
            server.to_string(),
            MockServerInvocation {
                command: trg_binary.as_path().to_string_lossy().into_owned(),
                args: vec![
                    "ai".to_string(),
                    "skills".to_string(),
                    "eval".to_string(),
                    "mock-server".to_string(),
                    "--mocks-dir".to_string(),
                    server_dir.to_string_lossy().into_owned(),
                    "--server".to_string(),
                    server.to_string(),
                    "--calls-file".to_string(),
                    calls_path.to_string_lossy().into_owned(),
                ],
                env: BTreeMap::new(),
            },
        );
    }

    write_mcp_config(run_dir, &servers, &server_env.recorded, write_file)?;
    let launch_dir = run_dir.join(MCP_LAUNCH_DIR_NAME);
    create_dir(&launch_dir)?;
    let (json_path, toml_path) = write_mcp_config(&launch_dir, &servers, &server_env.handed(), write_owner_only_file)?;

    MaterializedMcpConfig::parse(json_path, toml_path).map_err(|detail| MocksError::UnmaterializableConfig { detail })
}

#[path = "mocks_types/__type_13_mockserverbinary.rs"]
mod __type_13_mockserverbinary;
pub use self::__type_13_mockserverbinary::MockServerBinary;

/// The run directory as a path that means the same thing from any working directory.
fn absolute_run_dir(run_dir: &Path) -> Result<PathBuf, MocksError> {
    create_dir(run_dir)?;
    fs::canonicalize(run_dir).map_err(|source| MocksError::Io {
        path: run_dir.to_path_buf(),
        source,
    })
}

fn create_dir(dir: &Path) -> Result<(), MocksError> {
    fs::create_dir_all(dir).map_err(|source| MocksError::Io {
        path: dir.to_path_buf(),
        source,
    })
}

/// Write the mock server table into `dir` in both formats, every server carrying `env`.
fn write_mcp_config(
    dir: &Path,
    servers: &BTreeMap<String, MockServerInvocation>,
    env: &BTreeMap<String, String>,
    write: fn(&Path, &str) -> Result<(), MocksError>,
) -> Result<(PathBuf, PathBuf), MocksError> {
    let servers: BTreeMap<String, MockServerInvocation> = servers
        .iter()
        .map(|(name, invocation)| {
            let mut invocation = invocation.clone();
            invocation.env = env.clone();
            (name.clone(), invocation)
        })
        .collect();

    let json_path = dir.join(MCP_CONFIG_FILE_NAME);
    #[derive(Serialize)]
    struct McpConfig<'a> {
        #[serde(rename = "mcpServers")]
        servers: &'a BTreeMap<String, MockServerInvocation>,
    }
    let config = McpConfig { servers: &servers };
    write(
        &json_path,
        &serde_json::to_string_pretty(&config).expect("mcp config serializes"),
    )?;

    let toml_path = dir.join(MCP_CONFIG_TOML_FILE_NAME);
    let codex_config = CodexMcpServers { mcp_servers: servers };
    write(
        &toml_path,
        &toml::to_string(&codex_config).expect("mcp config serializes as toml"),
    )?;
    Ok((json_path, toml_path))
}

/// The config a harness is handed can carry exporter credentials, so it is readable by its
/// owner alone, the same as the `[otel]` table forwarded to codex.
fn write_owner_only_file(path: &Path, content: &str) -> Result<(), MocksError> {
    let io_error = |source| MocksError::Io {
        path: path.to_path_buf(),
        source,
    };
    let mut file = fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .mode(0o600)
        .open(path)
        .map_err(io_error)?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600)).map_err(io_error)?;
    file.write_all(content.as_bytes()).map_err(io_error)
}

fn write_file(path: &Path, content: &str) -> Result<(), MocksError> {
    fs::write(path, content).map_err(|source| MocksError::Io {
        path: path.to_path_buf(),
        source,
    })
}

fn merge_mock_dir(dir: &Path, set: &mut MockSet) -> Result<(), MocksError> {
    if !dir.is_dir() {
        return Ok(());
    }
    for server_entry in read_dir_sorted(dir)? {
        if !server_entry.is_dir() {
            continue;
        }
        let server = ServerName::from(file_name_str(&server_entry).as_str());
        for tool_entry in read_dir_sorted(&server_entry)? {
            if tool_entry.extension().and_then(|e| e.to_str()) != Some("md") {
                continue;
            }
            let tool_name = tool_entry.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
            let tool = ToolName::from(tool_name);
            let declaration = parse_mock_file(&tool_entry)?;
            set.servers.entry(server.clone()).or_default().insert(tool, declaration);
        }
    }
    Ok(())
}

fn read_dir_sorted(dir: &Path) -> Result<Vec<PathBuf>, MocksError> {
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(|source| MocksError::Io {
            path: dir.to_path_buf(),
            source,
        })?
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .collect();
    entries.sort();
    Ok(entries)
}

fn file_name_str(path: &Path) -> String {
    path.file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_string()
}

/// Parse a single mock declaration file and eagerly resolve any `{{file:<relative path>}}`
/// references against the directory the file itself is in.
///
/// Resolved from there rather than from the `mocks/` root so that a payload can sit beside
/// the tool that answers with it and two servers can each ship their own `payload.json`. A
/// file genuinely shared between servers is still reachable, by naming it `../shared.json`.
///
/// `{{file:...}}` never depends on a call's arguments, so resolving it here, at case
/// resolution time, means a missing referenced file is a loud failure before any subprocess
/// is spawned, rather than something a running mock server would have to explain. `{{input.
/// ...}}` placeholders are left untouched: they can only be resolved once an actual call
/// arrives, so that substitution happens inside the mock server process instead.
fn parse_mock_file(path: &Path) -> Result<MockDeclaration, MocksError> {
    let content = fs::read_to_string(path).map_err(|source| MocksError::Io {
        path: path.to_path_buf(),
        source,
    })?;

    let matter = Matter::<YAML>::new();
    let parsed = matter
        .parse(&content)
        .map_err(|source| MocksError::InvalidFrontmatter {
            path: path.to_path_buf(),
            source,
        })?;
    let data: Pod = parsed.data.ok_or_else(|| MocksError::MissingFrontmatter {
        path: path.to_path_buf(),
    })?;
    let fields = data.as_hashmap().map_err(|source| MocksError::InvalidFrontmatter {
        path: path.to_path_buf(),
        source,
    })?;

    let type_raw = fields
        .get("type")
        .and_then(|pod| pod.as_string().ok())
        .unwrap_or_else(|| "fixed".to_string());
    let mock_type = MockType::parse(&type_raw, path)?;

    let mut expect = BTreeMap::new();
    if let Some(expect_pod) = fields.get("expect") {
        let expect_map = expect_pod
            .as_hashmap()
            .map_err(|source| MocksError::UnsupportedConstraintShape {
                path: path.to_path_buf(),
                expect_path: "expect".to_string(),
                source: Some(source),
            })?;
        for (key, value_pod) in expect_map {
            let constraint = ExpectConstraint::from_pod(&value_pod, path, &key)?;
            expect.insert(ExpectPath(key), constraint);
        }
    }

    let error = fields.get("error").and_then(|pod| pod.as_string().ok());

    let body = resolve_file_references(&parsed.content, path)?;

    Ok(MockDeclaration {
        mock_type,
        expect,
        error,
        body,
    })
}

fn resolve_file_references(body: &str, mock_file: &Path) -> Result<String, MocksError> {
    let base = mock_file
        .parent()
        .expect("a mock file found by reading a directory sits in one");
    let mut out = String::with_capacity(body.len());
    let mut rest = body;
    while let Some(start) = rest.find("{{file:") {
        out.push_str(&rest[..start]);
        let after = &rest[start + "{{file:".len()..];
        let Some(end) = after.find("}}") else {
            out.push_str(&rest[start..]);
            rest = "";
            break;
        };
        let reference = after[..end].trim();
        let resolved_path = base.join(reference);
        let contents = fs::read_to_string(&resolved_path).map_err(|source| MocksError::FileReferenceNotFound {
            path: mock_file.to_path_buf(),
            reference: reference.to_string(),
            source,
        })?;
        out.push_str(&contents);
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    Ok(out)
}

/// Substitute `{{input.<dotted.path>}}` placeholders against a call's actual arguments.
///
/// An unresolvable placeholder is a hard error rather than an empty string: a mock body that
/// silently blanked out a field the skill was meant to read back would be indistinguishable
/// from a skill bug, so the mock server refuses the call by name instead of guessing.
pub fn substitute_input_placeholders(
    body: &str,
    server: &ServerName,
    tool: &ToolName,
    input: &serde_json::Value,
) -> Result<String, UnresolvedInputPlaceholderError> {
    let mut out = String::with_capacity(body.len());
    let mut rest = body;
    while let Some(start) = rest.find("{{input.") {
        out.push_str(&rest[..start]);
        let after = &rest[start + "{{input.".len()..];
        let Some(end) = after.find("}}") else {
            out.push_str(&rest[start..]);
            rest = "";
            break;
        };
        let dotted_path = after[..end].trim();
        let path = ExpectPath(dotted_path.to_string());
        let value = lookup_path(input, &path).ok_or_else(|| UnresolvedInputPlaceholderError {
            server: server.clone(),
            tool: tool.clone(),
            dotted_path: dotted_path.to_string(),
        })?;
        out.push_str(&value_as_text(value).unwrap_or_else(|| value.to_string()));
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    Ok(out)
}

#[path = "mocks_types/__type_14_mockcalloutcome.rs"]
mod __type_14_mockcalloutcome;
pub use self::__type_14_mockcalloutcome::MockCallOutcome;

#[path = "mocks_types/__type_15_mockcallanswer.rs"]
mod __type_15_mockcallanswer;
pub use self::__type_15_mockcallanswer::MockCallAnswer;

/// Resolve one `tools/call` against a fixed mock: check the call's arguments against
/// `expect`, then substitute `{{input....}}` into whichever of `body`/`error` answers the
/// call.
///
/// A violation does not stop the mock from answering as declared: the whole point of
/// recording it, rather than failing the call outright, is that a skill under test should
/// see the same tool response either way, and have the violation surface later as an
/// ordinary failing assertion instead of an inline protocol error a skill has to somehow
/// handle. An unresolved `{{input....}}` placeholder is a different kind of problem, a
/// mismatch between the mock's own text and the call it was written for, and that does stop
/// the call.
pub fn resolve_call(
    declaration: &MockDeclaration,
    server: &ServerName,
    tool: &ToolName,
    input: &serde_json::Value,
) -> MockCallOutcome {
    let violations = declaration.check_expectations(server, tool, input);
    let (raw, is_error) = match &declaration.error {
        Some(error_text) => (error_text.as_str(), true),
        None => (declaration.body.as_str(), false),
    };
    let answer = match substitute_input_placeholders(raw, server, tool, input) {
        Ok(text) => MockCallAnswer::Answered { text, is_error },
        Err(unresolved) => MockCallAnswer::Unresolved(unresolved),
    };
    MockCallOutcome { violations, answer }
}

#[path = "mocks_types/__type_16_mockcalllogentry.rs"]
mod __type_16_mockcalllogentry;
pub use self::__type_16_mockcalllogentry::MockCallLogEntry;

#[path = "mocks_types/__type_17_mockcalltimestamp.rs"]
mod __type_17_mockcalltimestamp;
pub use self::__type_17_mockcalltimestamp::MockCallTimestamp;

#[path = "mocks_types/__type_18_renderedmockcalls.rs"]
mod __type_18_renderedmockcalls;
pub use self::__type_18_renderedmockcalls::RenderedMockCalls;

#[cfg(test)]
#[path = "mocks_tests.rs"]
mod tests;
