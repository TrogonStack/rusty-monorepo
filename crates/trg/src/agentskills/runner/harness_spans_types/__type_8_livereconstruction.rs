#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// A reconstruction fed one line at a time, so a run can be watched while it executes
/// and stopped at the step that crossed one of its caps.
pub struct LiveReconstruction {
    pub(super) runner: Runner,
    pub(super) builder: StepBuilder,
    pub(super) content: ToolContent,
    pub(super) codex_turn: Option<CodexTurn>,
    pub(super) cursor_model: Option<String>,
    /// Whether the open opencode step has run a tool yet, which is where its model call ended.
    pub(super) opencode_tool_seen: bool,
}

impl LiveReconstruction {
    pub(super) fn begin(
        runner: Runner,
        started_at: SystemTime,
        request_model: Option<&str>,
        content: ToolContent,
    ) -> Self {
        Self {
            runner,
            builder: StepBuilder::new(started_at, request_model),
            content,
            codex_turn: None,
            cursor_model: None,
            opencode_tool_seen: false,
        }
    }

    /// Counts steps without keeping what any of them carried.
    pub fn counting(runner: Runner, started_at: SystemTime) -> Self {
        Self::begin(runner, started_at, None, ToolContent(false))
    }

    pub fn observe_line(&mut self, line: &[u8], at: SystemTime) {
        if let Some(event) = parse_event(line) {
            self.observe(&event, at);
        }
    }

    pub(super) fn observe(&mut self, event: &Value, at: SystemTime) {
        match self.runner {
            Runner::ClaudeCode => claude_code(&mut self.builder, event, at, self.content),
            Runner::Codex => codex(&mut self.builder, &mut self.codex_turn, event, at, self.content),
            Runner::CursorAgent => cursor_agent(&mut self.builder, &mut self.cursor_model, event, at, self.content),
            Runner::TrogonaiAgent => trogonai_agent(&mut self.builder, event, at, self.content),
            Runner::OpenCode => opencode(&mut self.builder, &mut self.opencode_tool_seen, event, at, self.content),
            Runner::Pi => pi(&mut self.builder, event, at, self.content),
        }
    }

    /// Tool calls seen so far, including any still running.
    pub fn tool_calls(&self) -> usize {
        self.builder.steps.iter().filter(|step| step.is_tool()).count() + self.builder.tools.len()
    }

    /// Model calls seen so far, including one still answering.
    pub fn model_calls(&self) -> usize {
        self.builder.steps.iter().filter(|step| !step.is_tool()).count() + usize::from(self.builder.turn.is_some())
    }

    pub(super) fn finish(mut self, ended: StreamEnd) -> Reconstruction {
        if self.runner == Runner::CursorAgent && self.builder.summary.response_model.is_none() {
            self.builder.summary.response_model = self.cursor_model.take();
        }
        // An opencode step whose tool already started had finished its model call there;
        // only the `step_finish` carrying its usage is missing. The stream ending now does
        // not stretch that call over the tool's run or fail it.
        if self.runner == Runner::OpenCode && self.opencode_tool_seen {
            self.builder.close_turn(None);
        }
        self.builder.finish(ended)
    }
}
