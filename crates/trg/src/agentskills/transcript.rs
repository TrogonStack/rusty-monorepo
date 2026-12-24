mod constants;
use constants::{INTERPRETER_FLAGS, STAGED_SKILL_DIRS};
pub use constants::{
    NORMALIZED_TRANSCRIPT_FILE, OPENCODE_ERROR_TYPE, OPENCODE_STEP_FINISH_TYPE, OPENCODE_STEP_START_TYPE,
    PI_MESSAGE_END_TYPE, TROGONAI_AGENT_RESULT_TYPE,
};
use std::fmt;
use std::path::{Component, Path, PathBuf};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::prompt::{SkillName, StagedSkillDir};
use super::redact::RedactedTranscript;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema)]
pub struct ToolName(String);

impl ToolName {
    pub fn new(value: impl Into<String>) -> Option<Self> {
        let value = value.into();
        if value.trim().is_empty() {
            return None;
        }
        Some(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn eq_ignore_case(&self, other: &str) -> bool {
        self.0.eq_ignore_ascii_case(other)
    }
}

impl fmt::Display for ToolName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[path = "transcript_types/__type_1_transcriptevent.rs"]
mod __type_1_transcriptevent;
pub use self::__type_1_transcriptevent::TranscriptEvent;

#[path = "transcript_types/__type_2_workspaceboundary.rs"]
mod __type_2_workspaceboundary;
pub use self::__type_2_workspaceboundary::WorkspaceBoundary;

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|home| !home.as_os_str().is_empty())
}

/// The path a named argument refers to on the host, or `None` when it names a
/// home directory that cannot be located.
///
/// A leading `~` names the host home directory, so joining it onto the workspace
/// root would read `~/.cursor/plugins/x/SKILL.md` as a file inside the workspace
/// and hide the very escape this boundary exists to report. A home that cannot be
/// located is not inside the workspace either, so it stays outside the boundary
/// rather than resolving to it.
fn host_path(candidate: &str, home: Option<PathBuf>) -> Option<PathBuf> {
    let Some(rest) = candidate.strip_prefix('~') else {
        return Some(PathBuf::from(candidate));
    };
    match rest.strip_prefix('/') {
        Some(tail) => Some(home?.join(tail)),
        None if rest.is_empty() => home,
        // `~other/...` names another user's home, which is never the workspace.
        None => None,
    }
}

#[path = "transcript_types/__type_3_stagedskill.rs"]
mod __type_3_stagedskill;
pub use self::__type_3_stagedskill::StagedSkill;

#[path = "transcript_types/__type_4_stagedskillname.rs"]
mod __type_4_stagedskillname;
pub use self::__type_4_stagedskillname::StagedSkillName;

#[path = "transcript_types/__type_5_workspaceescape.rs"]
mod __type_5_workspaceescape;
pub use self::__type_5_workspaceescape::WorkspaceEscape;

/// Resolves `..` and `.` without touching the filesystem, since an escaping path
/// may not exist by the time the transcript is read.
fn lexical_resolve(root: &Path, candidate: &Path) -> PathBuf {
    let mut resolved = if candidate.is_absolute() {
        PathBuf::new()
    } else {
        root.to_path_buf()
    };
    for component in candidate.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                resolved.pop();
            }
            other => resolved.push(other.as_os_str()),
        }
    }
    resolved
}

#[path = "transcript_types/__type_6_toolvisibility.rs"]
mod __type_6_toolvisibility;
pub use self::__type_6_toolvisibility::ToolVisibility;

#[path = "transcript_types/__type_7_normalizedtranscript.rs"]
mod __type_7_normalizedtranscript;
pub use self::__type_7_normalizedtranscript::NormalizedTranscript;

#[path = "transcript_types/__type_8_skillengagement.rs"]
mod __type_8_skillengagement;
pub use self::__type_8_skillengagement::SkillEngagement;

#[path = "transcript_types/__type_9_transcriptformat.rs"]
mod __type_9_transcriptformat;
pub use self::__type_9_transcriptformat::TranscriptFormat;

fn terminal_ok_flag(value: &serde_json::Value) -> bool {
    !value.get("is_error").and_then(|v| v.as_bool()).unwrap_or(false)
}

/// Whether a trogonai-agent `result` names an `error`. trogonai-agent writes the field as `null` on success, so
/// its presence alone says nothing.
pub fn trogonai_agent_result_names_error(result: &serde_json::Value) -> bool {
    result.get("error").is_some_and(|error| !error.is_null())
}

/// Accumulates normalized events and, in the same pass, the paths that left the
/// workspace, so the escape report is derived from the same reading of the stream
/// that the events are.
struct TranscriptBuilder<'a> {
    boundary: &'a WorkspaceBoundary,
    events: Vec<TranscriptEvent>,
    workspace_escapes: Vec<WorkspaceEscape>,
}

impl<'a> TranscriptBuilder<'a> {
    fn new(boundary: &'a WorkspaceBoundary) -> Self {
        Self {
            boundary,
            events: Vec::new(),
            workspace_escapes: Vec::new(),
        }
    }

    fn assistant_text(&mut self, text: &str) {
        if text.trim().is_empty() {
            return;
        }
        self.events
            .push(TranscriptEvent::AssistantText { text: text.to_string() });
    }

    fn tool_call(&mut self, tool: ToolName, arguments: ToolArguments) {
        let named = arguments
            .paths
            .iter()
            .cloned()
            .chain(arguments.commands.iter().flat_map(|command| command_operands(command)));
        for path in named {
            if !self.boundary.contains(&path) {
                self.workspace_escapes.push(WorkspaceEscape {
                    tool: tool.clone(),
                    path,
                });
            }
        }
        self.events.push(TranscriptEvent::ToolCall {
            tool,
            paths: arguments.into_event_paths(),
        });
    }

    fn terminal(&mut self, ok: bool) {
        self.events.push(TranscriptEvent::Terminal { ok });
    }

    fn finish(self, runner: &str, tool_visibility: ToolVisibility) -> NormalizedTranscript {
        let mut transcript = NormalizedTranscript::new(runner, tool_visibility, self.events);
        transcript.workspace_escapes = self.workspace_escapes;
        transcript
    }
}

/// The arguments of one tool call, split by what each one can be read as.
///
/// `paths` name a file outright. `commands` name a program and its operands, so a
/// path can be recovered from them without being asserted. Everything else, such
/// as a search pattern, may mention a path without naming one and stays in
/// `texts`, where skill-engagement detection can still read it.
#[derive(Debug, Default)]
struct ToolArguments {
    paths: Vec<String>,
    commands: Vec<String>,
    texts: Vec<String>,
}

impl ToolArguments {
    fn from_object(
        input: Option<&serde_json::Value>,
        path_keys: &[&str],
        command_keys: &[&str],
        text_keys: &[&str],
    ) -> Self {
        let Some(object) = input.and_then(|value| value.as_object()) else {
            return Self::default();
        };
        let collect = |keys: &[&str]| -> Vec<String> {
            keys.iter()
                .filter_map(|key| object.get(*key))
                .filter_map(|value| value.as_str())
                .filter(|value| !value.trim().is_empty())
                .map(str::to_string)
                .collect()
        };
        Self {
            paths: collect(path_keys),
            commands: collect(command_keys),
            texts: collect(text_keys),
        }
    }

    fn from_paths(paths: Vec<String>) -> Self {
        Self {
            paths,
            ..Self::default()
        }
    }

    fn from_command(command: &str) -> Self {
        Self {
            commands: vec![command.to_string()],
            ..Self::default()
        }
    }

    fn into_event_paths(self) -> Vec<String> {
        let mut all = self.paths;
        all.extend(self.commands);
        all.extend(self.texts);
        all
    }
}

/// The operands of a command that name a path on the host.
///
/// This is not a shell parse. The program is skipped, since `/bin/zsh -lc '...'`
/// names an interpreter rather than a file the run reached for, and the payload of
/// an interpreter flag is scanned as the nested command it is. Only a token
/// beginning with `/`, `~`, or `..` can be read as naming a path without guessing,
/// which is enough for the escapes that matter here: a run that reaches a skill or
/// a host file through a shell instead of a file tool.
fn command_operands(command: &str) -> Vec<String> {
    let mut operands = Vec::new();
    let mut skip_program = true;
    for token in named_tokens(command) {
        if std::mem::take(&mut skip_program) {
            continue;
        }
        if INTERPRETER_FLAGS.contains(&token.as_str()) {
            skip_program = true;
            continue;
        }
        if token.starts_with('/') || token.starts_with('~') || token.starts_with("..") {
            operands.push(token);
        }
    }
    operands
}

/// The tokens of a named argument, each stripped of the quoting a command line
/// carries around it.
///
/// One argument can name several paths, since a command-style tool records its
/// whole command line, and the tokens are how they are told apart. The quoting is
/// what says where a token ends: whitespace alone tears a quoted path that holds a
/// space in two, and the tail of a torn host skill path still reads as a skill
/// directory of this run's own. The payload of an interpreter flag is a command
/// line in its own right, so it is opened into its own tokens and a path reached
/// through a shell is a token like any other. Every reader tokenizes the same way,
/// so a token that named a path can be compared against a recorded escape by
/// equality.
fn named_tokens(named: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut token = String::new();
    let mut quote: Option<char> = None;
    let mut nested = false;
    for character in named.chars() {
        match quote {
            Some(open) if character == open => quote = None,
            Some(_) => token.push(character),
            None if character == '\'' || character == '"' || character == '`' => quote = Some(character),
            None if character.is_whitespace() => push_token(&mut tokens, std::mem::take(&mut token), &mut nested),
            None => token.push(character),
        }
    }
    push_token(&mut tokens, token, &mut nested);
    tokens
}

fn push_token(tokens: &mut Vec<String>, token: String, nested: &mut bool) {
    if token.is_empty() {
        return;
    }
    if std::mem::take(nested) {
        tokens.extend(named_tokens(&token));
        return;
    }
    *nested = INTERPRETER_FLAGS.contains(&token.as_str());
    tokens.push(token);
}

pub fn ndjson_values(stdout: &RedactedTranscript) -> Vec<serde_json::Value> {
    stdout
        .as_str()
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect()
}

fn content_blocks(value: &serde_json::Value) -> Option<&Vec<serde_json::Value>> {
    value
        .get("message")
        .and_then(|message| message.get("content"))
        .and_then(|content| content.as_array())
}

/// Normalizes the Anthropic `stream-json` event family.
///
/// Only the shapes this repository already relies on are recognized. Anything
/// unrecognized is skipped rather than guessed at.
pub fn normalize_stream_json(
    runner: &str,
    stdout: &RedactedTranscript,
    boundary: &WorkspaceBoundary,
) -> NormalizedTranscript {
    const PATH_KEYS: &[&str] = &["file_path", "path", "notebook_path"];
    const COMMAND_KEYS: &[&str] = &["command"];
    const TEXT_KEYS: &[&str] = &["pattern", "skill"];

    let mut builder = TranscriptBuilder::new(boundary);

    for value in ndjson_values(stdout) {
        match value.get("type").and_then(|v| v.as_str()) {
            Some("assistant") => {
                let Some(blocks) = content_blocks(&value) else { continue };
                for block in blocks {
                    match block.get("type").and_then(|v| v.as_str()) {
                        Some("text") => {
                            if let Some(text) = block.get("text").and_then(|v| v.as_str()) {
                                builder.assistant_text(text);
                            }
                        }
                        Some("tool_use") => {
                            let Some(tool) = block.get("name").and_then(|v| v.as_str()).and_then(ToolName::new) else {
                                continue;
                            };
                            builder.tool_call(
                                tool,
                                ToolArguments::from_object(block.get("input"), PATH_KEYS, COMMAND_KEYS, TEXT_KEYS),
                            );
                        }
                        _ => {}
                    }
                }
            }
            Some("result") => builder.terminal(terminal_ok_flag(&value)),
            _ => {}
        }
    }

    builder.finish(runner, ToolVisibility::Observed)
}

/// Normalizes the cursor-agent `stream-json` event family.
///
/// A `tool_call` event carries exactly one `<name>ToolCall` member, and that
/// member name is the tool's own name. Only the `started` subtype is read, since
/// `completed` repeats the same call with its result attached.
pub fn normalize_cursor_stream_json(
    runner: &str,
    stdout: &RedactedTranscript,
    boundary: &WorkspaceBoundary,
) -> NormalizedTranscript {
    const CALL_SUFFIX: &str = "ToolCall";
    const PATH_KEYS: &[&str] = &["path", "targetDirectory"];
    const COMMAND_KEYS: &[&str] = &["command"];
    const TEXT_KEYS: &[&str] = &["globPattern", "pattern"];

    let mut builder = TranscriptBuilder::new(boundary);

    for value in ndjson_values(stdout) {
        match value.get("type").and_then(|v| v.as_str()) {
            Some("assistant") => {
                let Some(blocks) = content_blocks(&value) else { continue };
                for block in blocks {
                    if block.get("type").and_then(|v| v.as_str()) != Some("text") {
                        continue;
                    }
                    if let Some(text) = block.get("text").and_then(|v| v.as_str()) {
                        builder.assistant_text(text);
                    }
                }
            }
            Some("tool_call") => {
                if value.get("subtype").and_then(|v| v.as_str()) != Some("started") {
                    continue;
                }
                let Some(call) = value.get("tool_call").and_then(|v| v.as_object()) else {
                    continue;
                };
                let Some((member, body)) = call.iter().find(|(member, _)| member.ends_with(CALL_SUFFIX)) else {
                    continue;
                };
                let Some(tool) = ToolName::new(member.trim_end_matches(CALL_SUFFIX)) else {
                    continue;
                };
                builder.tool_call(
                    tool,
                    ToolArguments::from_object(body.get("args"), PATH_KEYS, COMMAND_KEYS, TEXT_KEYS),
                );
            }
            Some("result") => builder.terminal(terminal_ok_flag(&value)),
            _ => {}
        }
    }

    builder.finish(runner, ToolVisibility::Observed)
}

/// Normalizes the codex `--json` thread event family.
///
/// codex reaches the filesystem through a shell rather than through named file
/// tools, so its tool vocabulary is `command_execution` and `file_change`. Only
/// `file_change` names paths the boundary can be checked against; a command is
/// kept as text.
pub fn normalize_codex_thread_jsonl(
    runner: &str,
    stdout: &RedactedTranscript,
    boundary: &WorkspaceBoundary,
) -> NormalizedTranscript {
    let mut builder = TranscriptBuilder::new(boundary);

    for value in ndjson_values(stdout) {
        let event = value.get("type").and_then(|v| v.as_str());
        if event == Some("turn.completed") {
            builder.terminal(true);
            continue;
        }
        let Some(item) = value.get("item") else { continue };
        let item_type = item.get("type").and_then(|v| v.as_str());
        match (event, item_type) {
            (Some("item.completed"), Some("agent_message")) => {
                if let Some(text) = item.get("text").and_then(|v| v.as_str()) {
                    builder.assistant_text(text);
                }
            }
            (Some("item.started"), Some("command_execution")) => {
                let Some(command) = item.get("command").and_then(|v| v.as_str()) else {
                    continue;
                };
                let Some(tool) = ToolName::new("command_execution") else {
                    continue;
                };
                builder.tool_call(tool, ToolArguments::from_command(command));
            }
            (Some("item.started"), Some("file_change")) => {
                let paths = item
                    .get("changes")
                    .and_then(|changes| changes.as_array())
                    .map(|changes| {
                        changes
                            .iter()
                            .filter_map(|change| change.get("path"))
                            .filter_map(|path| path.as_str())
                            .filter(|path| !path.trim().is_empty())
                            .map(str::to_string)
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
                let Some(tool) = ToolName::new("file_change") else {
                    continue;
                };
                builder.tool_call(tool, ToolArguments::from_paths(paths));
            }
            _ => {}
        }
    }

    builder.finish(runner, ToolVisibility::Observed)
}

/// Normalizes the trogonai-agent `stream-json` event family.
///
/// Every line but the last is an envelope whose `event` carries the observation; the last
/// is the run's `result`, which has a top-level `type` instead. trogonai-agent streams assistant text
/// in chunks as the model produces it, so consecutive chunks are joined into one
/// `assistant_text` event, and a tool call or the end of the run is what separates two of
/// them. A tool's arguments arrive as a JSON document in a string, which is parsed before
/// its paths and commands are read.
pub fn normalize_trogonai_agent_stream_json(
    runner: &str,
    stdout: &RedactedTranscript,
    boundary: &WorkspaceBoundary,
) -> NormalizedTranscript {
    const PATH_KEYS: &[&str] = &["path", "old_path", "new_path", "source", "destination"];
    const COMMAND_KEYS: &[&str] = &["command"];
    // `name` is the skill trogonai-agent's own `skill` tool was asked to load.
    const TEXT_KEYS: &[&str] = &["pattern", "query", "name"];

    let mut builder = TranscriptBuilder::new(boundary);
    let mut text = String::new();

    for value in ndjson_values(stdout) {
        if value.get("type").and_then(|v| v.as_str()) == Some(TROGONAI_AGENT_RESULT_TYPE) {
            builder.assistant_text(&std::mem::take(&mut text));
            let ok = value.get("exit_code").and_then(|v| v.as_i64()) == Some(0)
                && !trogonai_agent_result_names_error(&value);
            builder.terminal(ok);
            continue;
        }
        let Some(event) = value.get("event") else { continue };
        match event.get("type").and_then(|v| v.as_str()) {
            Some("text_chunk") => {
                if event.get("origin").and_then(|v| v.as_str()) != Some("assistant") {
                    continue;
                }
                if let Some(chunk) = event.get("text").and_then(|v| v.as_str()) {
                    text.push_str(chunk);
                }
            }
            Some("tool_started") => {
                builder.assistant_text(&std::mem::take(&mut text));
                let Some(tool) = event.get("tool_name").and_then(|v| v.as_str()).and_then(ToolName::new) else {
                    continue;
                };
                let arguments = event
                    .get("arguments_json")
                    .and_then(|v| v.as_str())
                    .and_then(|json| serde_json::from_str::<serde_json::Value>(json).ok());
                builder.tool_call(
                    tool,
                    ToolArguments::from_object(arguments.as_ref(), PATH_KEYS, COMMAND_KEYS, TEXT_KEYS),
                );
            }
            _ => {}
        }
    }
    builder.assistant_text(&text);

    builder.finish(runner, ToolVisibility::Observed)
}

/// Normalizes opencode's `--format json` stream.
///
/// opencode streams a tool once, when it has finished, with its arguments as an object under
/// `part.state.input`. Text arrives whole, one `text` event per message part. The run has no
/// closing summary: it ended well when its last step stopped on its own and no `error` event
/// came.
pub fn normalize_opencode_json(
    runner: &str,
    stdout: &RedactedTranscript,
    boundary: &WorkspaceBoundary,
) -> NormalizedTranscript {
    const PATH_KEYS: &[&str] = &["path", "filePath", "file_path"];
    const COMMAND_KEYS: &[&str] = &["command"];
    // `name` is the skill opencode's own `skill` tool was asked to load.
    const TEXT_KEYS: &[&str] = &["pattern", "query", "name"];

    let mut builder = TranscriptBuilder::new(boundary);
    let mut failed = false;
    let mut stopped = false;

    for value in ndjson_values(stdout) {
        match value.get("type").and_then(|v| v.as_str()) {
            Some("text") => {
                if let Some(text) = value.pointer("/part/text").and_then(|v| v.as_str()) {
                    builder.assistant_text(text);
                }
            }
            Some("tool_use") => {
                let Some(tool) = value
                    .pointer("/part/tool")
                    .and_then(|v| v.as_str())
                    .and_then(ToolName::new)
                else {
                    continue;
                };
                builder.tool_call(
                    tool,
                    ToolArguments::from_object(value.pointer("/part/state/input"), PATH_KEYS, COMMAND_KEYS, TEXT_KEYS),
                );
            }
            Some(OPENCODE_STEP_FINISH_TYPE) => {
                stopped = value.pointer("/part/reason").and_then(|v| v.as_str()) == Some("stop");
            }
            Some(OPENCODE_ERROR_TYPE) => failed = true,
            _ => {}
        }
    }
    if failed {
        builder.terminal(false);
    } else if stopped {
        builder.terminal(true);
    }

    builder.finish(runner, ToolVisibility::Observed)
}

/// The assistant message a pi `message_end` event closes, when it closes one.
pub fn pi_assistant_message(event: &serde_json::Value) -> Option<&serde_json::Value> {
    if event.get("type").and_then(|v| v.as_str()) != Some(PI_MESSAGE_END_TYPE) {
        return None;
    }
    let message = event.get("message")?;
    (message.get("role").and_then(|v| v.as_str()) == Some("assistant")).then_some(message)
}

/// Whether a pi assistant message ended on a failure rather than an answer or a tool call.
pub fn pi_stop_failed(message: &serde_json::Value) -> bool {
    matches!(
        message.get("stopReason").and_then(|v| v.as_str()),
        Some("error" | "aborted")
    )
}

/// Normalizes pi's `--mode json` stream.
///
/// A tool's arguments arrive as an object when its execution starts. Assistant text is read
/// from each assistant message once it has ended, which is the authoritative copy of what
/// the stream's deltas built up. The run ended well when its last assistant message stopped
/// on its own rather than on an error or an abort. A message that stopped to call a tool
/// ends nothing: the run still owes the tool's result and the next reply, so a stream cut
/// off there records no terminal at all.
pub fn normalize_pi_json(
    runner: &str,
    stdout: &RedactedTranscript,
    boundary: &WorkspaceBoundary,
) -> NormalizedTranscript {
    const PATH_KEYS: &[&str] = &["path"];
    const COMMAND_KEYS: &[&str] = &["command"];
    const TEXT_KEYS: &[&str] = &["pattern", "query", "name"];

    let mut builder = TranscriptBuilder::new(boundary);
    let mut last_ok = None;

    for value in ndjson_values(stdout) {
        if let Some(message) = pi_assistant_message(&value) {
            let text = message
                .get("content")
                .and_then(|v| v.as_array())
                .into_iter()
                .flatten()
                .filter(|block| block.get("type").and_then(|v| v.as_str()) == Some("text"))
                .filter_map(|block| block.get("text").and_then(|v| v.as_str()))
                .collect::<Vec<_>>()
                .join("\n");
            builder.assistant_text(&text);
            let stopped_for_tool = message.get("stopReason").and_then(|v| v.as_str()) == Some("toolUse");
            last_ok = (!stopped_for_tool).then(|| !pi_stop_failed(message));
            continue;
        }
        if value.get("type").and_then(|v| v.as_str()) == Some("tool_execution_start") {
            let Some(tool) = value.get("toolName").and_then(|v| v.as_str()).and_then(ToolName::new) else {
                continue;
            };
            builder.tool_call(
                tool,
                ToolArguments::from_object(value.get("args"), PATH_KEYS, COMMAND_KEYS, TEXT_KEYS),
            );
        }
    }
    if let Some(ok) = last_ok {
        builder.terminal(ok);
    }

    builder.finish(runner, ToolVisibility::Observed)
}

pub fn normalized_transcript_path(transcript_path: &std::path::Path) -> std::path::PathBuf {
    transcript_path
        .parent()
        .map(|parent| parent.join(NORMALIZED_TRANSCRIPT_FILE))
        .unwrap_or_else(|| std::path::PathBuf::from(NORMALIZED_TRANSCRIPT_FILE))
}

pub fn write_normalized_transcript(
    transcript_path: &std::path::Path,
    transcript: &NormalizedTranscript,
) -> std::io::Result<()> {
    let path = normalized_transcript_path(transcript_path);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, serde_json::to_vec_pretty(transcript)?)
}

pub fn read_normalized_transcript(transcript_path: &std::path::Path) -> std::io::Result<NormalizedTranscript> {
    let path = normalized_transcript_path(transcript_path);
    let bytes = std::fs::read(path)?;
    serde_json::from_slice(&bytes).map_err(std::io::Error::other)
}

#[cfg(test)]
#[path = "transcript_tests.rs"]
mod tests;
