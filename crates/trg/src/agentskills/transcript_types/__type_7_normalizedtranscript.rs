#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct NormalizedTranscript {
    pub runner: String,
    pub tool_visibility: ToolVisibility,
    pub events: Vec<TranscriptEvent>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub workspace_escapes: Vec<WorkspaceEscape>,
    #[serde(default, skip_serializing_if = "StagedSkill::is_unrecorded")]
    pub staged_skill: StagedSkill,
}

impl NormalizedTranscript {
    pub fn new(runner: impl Into<String>, tool_visibility: ToolVisibility, events: Vec<TranscriptEvent>) -> Self {
        Self {
            runner: runner.into(),
            tool_visibility,
            events,
            workspace_escapes: Vec::new(),
            staged_skill: StagedSkill::default(),
        }
    }

    /// What the run staged, which the transcript carries because grading reads the
    /// transcript back rather than the run that wrote it.
    pub fn staged_at(mut self, staged_skill: StagedSkill) -> Self {
        self.staged_skill = staged_skill;
        self
    }

    pub fn escaped_workspace(&self) -> bool {
        !self.workspace_escapes.is_empty()
    }

    pub fn unavailable(runner: impl Into<String>) -> Self {
        Self::new(runner, ToolVisibility::Unavailable, Vec::new())
    }

    pub fn tool_calls(&self) -> impl Iterator<Item = &ToolName> {
        self.events.iter().filter_map(|event| match event {
            TranscriptEvent::ToolCall { tool, .. } => Some(tool),
            _ => None,
        })
    }

    pub fn tool_call_count(&self, name: &str) -> usize {
        self.tool_calls().filter(|tool| tool.eq_ignore_case(name)).count()
    }

    /// Every call the run made, paired with the values that call named.
    ///
    /// The values are what a harness reported the call being given, not the JSON
    /// input it was given: the shape of that JSON belongs to one harness, so a
    /// reader written against its key names would answer nothing on another.
    pub fn tool_call_inputs(&self) -> impl Iterator<Item = (&ToolName, &[String])> {
        self.events.iter().filter_map(|event| match event {
            TranscriptEvent::ToolCall { tool, paths } => Some((tool, paths.as_slice())),
            _ => None,
        })
    }

    pub fn tool_sequence(&self) -> Vec<&ToolName> {
        self.tool_calls().collect()
    }

    /// How the run engaged the staged skill, if it can be determined at all.
    ///
    /// Two signals are harness-agnostic. A harness may expose a first-class skill
    /// tool that names the skill it invoked, and any harness that reports tool inputs
    /// reveals engagement when a call references the path we staged the skill at.
    ///
    /// Neither signal is read against what some run could have staged. A harness
    /// carries skills of its own, so the arm that stages no skill has none to engage
    /// and a run that invoked one installed on the host reached for a skill that was
    /// never under test. Reading either as engagement would cost the comparison its
    /// control arm.
    pub fn skill_engagement(&self) -> SkillEngagement {
        if !self.tool_visibility.is_observed() {
            return SkillEngagement::NotObservable;
        }
        for event in &self.events {
            let TranscriptEvent::ToolCall { tool, paths } = event else {
                continue;
            };
            if tool.eq_ignore_case("Skill") && self.invoked_the_staged_skill(paths) {
                return SkillEngagement::NativeSkillTool;
            }
            if paths.iter().any(|path| self.references_staged_skill(path)) {
                return SkillEngagement::StagedPathReference;
            }
        }
        SkillEngagement::NotEngaged
    }

    /// Whether a native skill tool call invoked the skill this run staged.
    ///
    /// A harness carries skills of its own, so the call names which one it reached
    /// for and nothing else in it does. Crediting every such call would score a run
    /// that used a skill installed on the host as having used the one it was given,
    /// and would leave a case that stages several skills with no way to ask which
    /// one the agent picked.
    ///
    /// A run that staged no skill has no name to match, and the arm that recorded
    /// no name cannot say which skill the call invoked, so each keeps the reading it
    /// already had rather than being turned into a run that engaged nothing.
    pub(super) fn invoked_the_staged_skill(&self, named: &[String]) -> bool {
        let Some(name) = self.staged_skill.recorded_name() else {
            return !self.staged_skill.stages_nothing();
        };
        named
            .iter()
            .flat_map(|value| self.tokens_worth_reading(value))
            .any(|token| name.named_by(&token))
    }

    /// Whether what the run named is the skill this run staged.
    ///
    /// An unannounced case stages under a plain directory name that also appears
    /// in the harness's own skill install paths, so a path that left the
    /// workspace is somebody else's skill and never this run's, and a path inside
    /// the workspace is read against the one directory this run staged at rather
    /// than against every directory some run could stage at.
    ///
    /// A token is still only the text a tool call carried. A transcript does not
    /// say which directory a command ran in, so a relative path reached after a
    /// `cd`, or a search pattern quoting the staged directory, reads as a path to
    /// it. Resolving the text against the workspace root would not tell those
    /// apart either, since what is missing is where the run stood.
    pub(super) fn references_staged_skill(&self, named: &str) -> bool {
        self.tokens_worth_reading(named)
            .iter()
            .any(|token| self.staged_skill.named_by(token))
    }

    /// The tokens of a named argument that could still be this run's own.
    ///
    /// A command-style tool records its whole command line, and one command line
    /// can name this run's skill and a host one at once, so each token is judged
    /// on its own. Cutting the escaping paths out of the text instead would let
    /// one short escape decide the reading of every other call: an escape of `/`
    /// takes the separator that `STAGED_SKILL_DIRS` is written in out of the
    /// text, and an escape of `~` leaves the rest of a host skill path behind to
    /// be counted as this run's.
    pub(super) fn tokens_worth_reading(&self, named: &str) -> Vec<String> {
        if self.left_the_workspace(named) {
            return Vec::new();
        }
        named_tokens(named)
            .into_iter()
            .filter(|token| !self.left_the_workspace(token))
            .collect()
    }

    pub(super) fn left_the_workspace(&self, named: &str) -> bool {
        self.workspace_escapes.iter().any(|escape| escape.path == named)
    }
}
