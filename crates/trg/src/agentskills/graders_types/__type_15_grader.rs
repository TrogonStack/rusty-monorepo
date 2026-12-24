#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Grader {
    Regex {
        pattern: RegexPattern,
        #[serde(default)]
        target: GradeTarget,
        #[serde(default)]
        negate: bool,
        #[serde(default, skip_serializing_if = "RegexFlags::is_empty")]
        flags: RegexFlags,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        count: Option<MatchCount>,
        #[serde(default, skip_serializing_if = "TextNormalization::is_default")]
        normalize: TextNormalization,
    },
    Contains {
        text: NonEmptyString,
        #[serde(default)]
        target: GradeTarget,
        #[serde(default)]
        case: MatchCase,
        #[serde(default)]
        negate: bool,
        #[serde(default, skip_serializing_if = "TextNormalization::is_default")]
        normalize: TextNormalization,
    },
    /// Is a name present as a whole token, rather than as part of a longer one?
    Identifier {
        identifier: Identifier,
        #[serde(default)]
        target: GradeTarget,
        #[serde(default = "case_sensitive", skip_serializing_if = "is_case_sensitive")]
        #[schemars(extend("default" = "sensitive"))]
        case: MatchCase,
        #[serde(default, skip_serializing_if = "TextNormalization::is_default")]
        normalize: TextNormalization,
        #[serde(flatten)]
        occurrences: OccurrenceBounds,
    },
    FileExists {
        path: GlobPattern,
        #[serde(default = "default_exists", skip_serializing_if = "is_default_exists")]
        exists: bool,
    },
    ToolUsed {
        tool: ToolName,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        input_match: Option<RegexPattern>,
        #[serde(flatten)]
        calls: CallBounds,
    },
    ToolOrder {
        #[serde(flatten)]
        check: ToolOrderCheck,
    },
    SkillUsed {
        #[serde(default, skip_serializing_if = "is_not_negated")]
        #[schemars(extend("default" = false))]
        negate: bool,
    },
    /// Fails when the final text carries tool-call markup and the run made no
    /// real tool call at all. Any real call passes it; the markup is not matched
    /// against the calls the run made.
    NoFakeToolCalls,
    Llm {
        criterion: NonEmptyString,
        #[serde(default, skip_serializing_if = "is_default_target")]
        #[schemars(with = "GradeTarget", extend("default" = "final_text"))]
        target: TargetDeclaration,
    },
    ValidJson {
        #[serde(default)]
        target: GradeTarget,
    },
    SchemaValidation {
        schema: RelativeSkillPath,
        #[serde(default)]
        target: GradeTarget,
    },
    // `target` is a plain `GradeTarget` rather than the `TargetDeclaration` the `llm`
    // grader carries, because a comparison always serializes its target: there is no
    // case here where the field should be omitted for having been left at its
    // default, which is the only distinction `TargetDeclaration` exists to preserve.
    /// Is this run at least as good as a reference output the suite already accepts?
    Baseline {
        reference: RelativeSkillPath,
        criterion: NonEmptyString,
        #[serde(default)]
        target: GradeTarget,
    },
}

impl Grader {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Regex { .. } => "regex",
            Self::Contains { .. } => "contains",
            Self::Identifier { .. } => "identifier",
            Self::FileExists { .. } => "file_exists",
            Self::ToolUsed { .. } => "tool_used",
            Self::ToolOrder { .. } => "tool_order",
            Self::SkillUsed { .. } => "skill_used",
            Self::NoFakeToolCalls => "no_fake_tool_calls",
            Self::Llm { .. } => "llm",
            Self::ValidJson { .. } => "valid_json",
            Self::SchemaValidation { .. } => "schema_validation",
            Self::Baseline { .. } => "baseline",
        }
    }

    /// What this grader reads, for the graders that read something. `file_exists`
    /// and the transcript graders answer from the run itself rather than from a
    /// target, so they name none.
    pub fn target(&self) -> Option<GradeTarget> {
        match self {
            Self::Regex { target, .. }
            | Self::Contains { target, .. }
            | Self::Identifier { target, .. }
            | Self::ValidJson { target }
            | Self::SchemaValidation { target, .. }
            | Self::Baseline { target, .. } => Some(target.clone()),
            Self::Llm { target, .. } => Some(target.resolve()),
            Self::FileExists { .. }
            | Self::ToolUsed { .. }
            | Self::ToolOrder { .. }
            | Self::SkillUsed { .. }
            | Self::NoFakeToolCalls => None,
        }
    }

    /// A human-readable restatement, so a typed grader can still populate the
    /// `assertion` field that the grading artifact and its consumers expect.
    pub fn describe(&self) -> String {
        match self {
            Self::Regex {
                pattern,
                target,
                negate,
                flags,
                count,
                normalize,
            } => {
                let verb = if *negate { "does not match" } else { "matches" };
                let exact = exact_suffix(*normalize);
                match count {
                    Some(n) => format!("{target} {verb} regex /{pattern}/{flags} exactly {n} time(s){exact}"),
                    None => format!("{target} {verb} regex /{pattern}/{flags}{exact}"),
                }
            }
            Self::Contains {
                text,
                target,
                case,
                negate,
                normalize,
            } => {
                let verb = if *negate { "does not contain" } else { "contains" };
                let suffix = match case {
                    MatchCase::Sensitive => " (case sensitive)",
                    MatchCase::Insensitive => "",
                };
                format!("{target} {verb} '{text}'{suffix}{}", exact_suffix(*normalize))
            }
            Self::Identifier {
                identifier,
                target,
                case,
                normalize,
                occurrences,
            } => {
                let counted = match occurrences.is_at_least_once() {
                    true => format!("{target} names identifier '{identifier}'"),
                    false => format!("{target} names identifier '{identifier}' {occurrences}"),
                };
                let suffix = match case {
                    MatchCase::Sensitive => "",
                    MatchCase::Insensitive => " (case insensitive)",
                };
                format!("{counted}{suffix}{}", exact_suffix(*normalize))
            }
            Self::FileExists { path, exists } => match exists {
                true => format!("file '{path}' exists"),
                false => format!("file '{path}' does not exist"),
            },
            Self::ToolUsed {
                tool,
                input_match,
                calls,
            } => {
                let counted = match calls.max() {
                    None if calls.min() == 1 => format!("tool '{tool}' was used"),
                    _ => format!("tool '{tool}' was used {calls}"),
                };
                match input_match {
                    Some(pattern) => format!("{counted}{}", naming(pattern)),
                    None => counted,
                }
            }
            Self::ToolOrder { check } => match check {
                ToolOrderCheck::Subsequence(tools) => {
                    let names = tools.iter().map(ToolName::as_str).collect::<Vec<_>>().join(" then ");
                    format!("tools were used in order: {names}")
                }
                ToolOrderCheck::Pair { before, after } => {
                    format!("tool {before} was used before tool {after}")
                }
            },
            Self::SkillUsed { negate } => match negate {
                true => "the skill was not engaged".to_string(),
                false => "the skill was engaged".to_string(),
            },
            Self::NoFakeToolCalls => {
                "final text carries no tool-call markup unless the run made a real tool call".to_string()
            }
            Self::Llm { criterion, target } => match target.resolve() {
                GradeTarget::FinalText => criterion.to_string(),
                other => format!("{other}: {criterion}"),
            },
            Self::ValidJson { target } => format!("{target} is valid json"),
            Self::SchemaValidation { schema, target } => format!("{target} validates against schema '{schema}'"),
            Self::Baseline {
                reference,
                criterion,
                target,
            } => format!("{target} is at least as good as baseline '{reference}' on: {criterion}"),
        }
    }

    pub fn needs_tool_visibility(&self) -> bool {
        matches!(
            self,
            Self::ToolUsed { .. } | Self::ToolOrder { .. } | Self::SkillUsed { .. } | Self::NoFakeToolCalls
        )
    }

    /// Whether the staging of the skill, rather than how well the run did the
    /// work it was asked to do, decides the verdict. Skill engagement is the
    /// harness-agnostic example, and the only one trg can recognise without
    /// being told: a tool-name check is specific to one harness's vocabulary, so
    /// it has to be marked by hand.
    ///
    /// A negated engagement check is settled by the arm just as much as a plain
    /// one. There is no skill to engage in the without-skill arm, so "not
    /// engaged" holds there for a run that did nothing at all.
    pub fn presupposes_the_skill(&self) -> bool {
        matches!(self, Self::SkillUsed { .. })
    }
}
