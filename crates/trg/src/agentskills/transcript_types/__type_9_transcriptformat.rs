#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// The native event vocabulary of a runner's streaming output.
///
/// Each variant names only events this repository has verified against the
/// runner's own output. Tool names stay in each harness's own vocabulary, since
/// renaming a shell invocation into an Anthropic tool name would assert an
/// equivalence the harness never claimed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TranscriptFormat {
    AnthropicStreamJson,
    CursorStreamJson,
    CodexThreadJsonl,
    TrogonaiAgentStreamJson,
    OpenCodeJson,
    PiJson,
}

impl TranscriptFormat {
    pub fn tool_visibility(self) -> ToolVisibility {
        match self {
            Self::AnthropicStreamJson
            | Self::CursorStreamJson
            | Self::CodexThreadJsonl
            | Self::TrogonaiAgentStreamJson
            | Self::OpenCodeJson
            | Self::PiJson => ToolVisibility::Observed,
        }
    }

    /// Normalizing takes the redacted transcript rather than the runner's raw
    /// bytes, so `events.json` cannot carry a secret that `transcript.jsonl`
    /// already had stripped.
    pub fn normalize(
        self,
        runner: &str,
        stdout: &RedactedTranscript,
        boundary: &WorkspaceBoundary,
    ) -> NormalizedTranscript {
        match self {
            Self::AnthropicStreamJson => normalize_stream_json(runner, stdout, boundary),
            Self::CursorStreamJson => normalize_cursor_stream_json(runner, stdout, boundary),
            Self::CodexThreadJsonl => normalize_codex_thread_jsonl(runner, stdout, boundary),
            Self::TrogonaiAgentStreamJson => normalize_trogonai_agent_stream_json(runner, stdout, boundary),
            Self::OpenCodeJson => normalize_opencode_json(runner, stdout, boundary),
            Self::PiJson => normalize_pi_json(runner, stdout, boundary),
        }
    }
}
