#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EvalCase {
    pub id: EvalCaseId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<NonEmptyString>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<NonEmptyString>,
    pub prompt: NonEmptyString,
    pub expected_output: NonEmptyString,
    #[serde(default)]
    pub files: Vec<EvalFixture>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<EvalPriority>,
    #[serde(default)]
    pub split: EvalSplit,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_secs: Option<u32>,
    /// How many times this case is drawn, for a case whose stability is the question or
    /// whose cost makes the suite default too expensive.
    ///
    /// Yields to an explicit `--attempts`, so an operator can still force a cheap smoke
    /// pass or a deep one over a whole suite. Absent means the case takes the pass default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attempts: Option<AttemptCount>,

    /// The model this case wants, for a case whose question is about one model in
    /// particular.
    ///
    /// Overrides `--runner-model` rather than narrowing it: unlike a tool grant, a model is
    /// not an authority the operator is capping, so there is nothing for a case to exceed.
    /// Absent means the case takes whatever the operator asked for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<ModelName>,
    /// Variables this case adds to its own run's environment, for a case whose inputs
    /// cannot be expressed as a file in the workspace.
    ///
    /// The sanctioned hole in the isolation `--environment` otherwise holds shut, which is
    /// why the names are confined to `EVAL_*`: a case that could name `PATH` or a
    /// credential variable would be rewriting the environment the policy promised rather
    /// than adding its own inputs to it. Absent means the run sees only what the policy
    /// admits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub env: Option<CaseEnv>,
    /// Text appended to the harness's own system prompt for this case, for a case whose
    /// question is about how the agent was instructed rather than about what it was asked.
    ///
    /// A harness that offers no way to append one cannot answer the question a case using
    /// this is asking, so such a run is recorded as not started rather than run without it:
    /// a run missing the instruction it was supposed to carry is not a weaker answer, it is
    /// an answer to a different question.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub append_system_prompt: Option<SystemPromptAppendix>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_output_files: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grader_hints: Option<HashMap<String, serde_json::Value>>,
    #[serde(
        default,
        deserialize_with = "deserialize_case_graders",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub graders: Vec<CaseGrader>,
    #[serde(default, skip_serializing_if = "is_announced")]
    pub skill_disclosure: SkillDisclosure,
    /// Other skill directories staged beside the one under test, present only to be passed
    /// over. See [`CompanionSkill`].
    ///
    /// Only an unannounced case may declare them, and a case that declares them anyway is
    /// refused when the suite loads rather than at the point one would have been staged.
    /// An announced prompt names the skill and the directory it sits in, so it has already
    /// made the routing decision a distractor exists to leave open; staging one would put a
    /// skill in the workspace that the prompt ruled out before the run began. Refusing it
    /// where the suite is read means both authoring layouts are covered by one check and
    /// the case never costs a run to find out, which the run-time refusals cannot claim:
    /// those exist for facts only the chosen harness can supply.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub companion_skills: Vec<CompanionSkill>,
    /// The state this case is asking about, for a case that is not asking about an empty
    /// directory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scaffold: Option<WorkspaceScaffold>,
    /// A transcript this case would resume before its own prompt, for a case that is not
    /// asking about a first turn. See [`ConversationHistory`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conversation_history: Option<ConversationHistory>,
    /// This case's own ceiling on what its run's harness may reach for.
    ///
    /// Narrows whatever the operator granted at the CLI; it can never widen it. Absent
    /// means the case adds no ceiling of its own, leaving the operator's grant whole.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allowed_tools: Option<ToolGrant>,
}

impl EvalCase {
    /// Whether the case declares any grader at all.
    pub fn has_checks(&self) -> bool {
        !self.graders.is_empty()
    }

    /// Whether any of the case's checks is about the run reaching for the skill,
    /// which is the one question an announcing prompt answers for it.
    pub fn checks_skill_engagement(&self) -> bool {
        self.graders
            .iter()
            .any(|declared| declared.grader.presupposes_the_skill())
    }
}
