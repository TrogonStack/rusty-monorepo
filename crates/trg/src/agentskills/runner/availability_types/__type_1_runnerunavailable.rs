#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunnerUnavailable {
    pub runner: Runner,
    pub binary_name: String,
    pub searched_paths: Vec<String>,
}

impl RunnerUnavailable {
    pub fn install_hint(&self) -> &'static str {
        match self.runner {
            Runner::Codex => "install Codex CLI and ensure `codex` is on PATH (see docs/how-to/troubleshooting.md#runner-setup)",
            Runner::ClaudeCode => {
                "install Claude Code and ensure `claude` is on PATH (see docs/how-to/troubleshooting.md#runner-setup)"
            }
            Runner::CursorAgent => {
                "install Cursor Agent CLI and ensure `cursor-agent` is on PATH (see docs/how-to/troubleshooting.md#runner-setup)"
            }
            Runner::TrogonaiAgent => {
                "install `trogonai-agent` and ensure it is on PATH (see docs/how-to/troubleshooting.md#runner-setup)"
            }
            Runner::OpenCode => {
                "install opencode and ensure `opencode` is on PATH (see docs/how-to/troubleshooting.md#runner-setup)"
            }
            Runner::Pi => "install pi and ensure `pi` is on PATH (see docs/how-to/troubleshooting.md#runner-setup)",
        }
    }
}
