mod constants;
use constants::{
    DOUBLE_QUOTE_VARIANTS, HYPHEN_VARIANTS, NO_MOCK_SERVER_REASON, SINGLE_QUOTE_VARIANTS, TOOL_CALL_MARKUP,
};
use std::borrow::Cow;
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

use regex::Regex;
use schemars::JsonSchema;
use serde::de::{self, Deserializer};
use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;

use super::call_bounds::CallBounds;
use super::evals::{EvalError, GlobPattern, NonEmptyString, RelativeSkillPath, Result};
use super::mocks::{RenderedMockCalls, MOCK_CALLS_LOG_NAME};
use super::transcript::{NormalizedTranscript, StagedSkill, ToolName};
use super::validation::ValidationError;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(schema_with = "regex_pattern_schema")]
pub struct RegexPattern(String);

fn regex_pattern_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    schemars::json_schema!({
        "type": "string",
        "minLength": 1,
        "format": "regex"
    })
}

impl RegexPattern {
    pub fn parse(value: impl Into<String>) -> std::result::Result<Self, regex::Error> {
        let value = value.into();
        Regex::new(&value)?;
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn compile(&self) -> Regex {
        Regex::new(&self.0).expect("pattern was validated at construction")
    }

    pub fn compile_with(&self, flags: &RegexFlags) -> Regex {
        let mut builder = regex::RegexBuilder::new(&self.0);
        flags.apply(&mut builder);
        builder.build().expect("pattern was validated at construction")
    }

    /// Compiles the pattern folded the same way as the text it is matched
    /// against, so a pattern naming a dash or a curly quote still finds one.
    /// Folding can turn a full-width character into a regex metacharacter, so
    /// the folded pattern is compiled afresh rather than assumed valid.
    pub fn compile_normalized(
        &self,
        flags: &RegexFlags,
        normalize: TextNormalization,
    ) -> std::result::Result<Regex, regex::Error> {
        let folded = normalize.for_pattern(&self.0);
        let mut builder = regex::RegexBuilder::new(&folded);
        flags.apply(&mut builder);
        builder.build()
    }
}

impl fmt::Display for RegexPattern {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for RegexPattern {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        Self::parse(value).map_err(|e| de::Error::custom(format!("invalid regex: {e}")))
    }
}

#[path = "graders_types/__type_1_regexflags.rs"]
mod __type_1_regexflags;
pub use self::__type_1_regexflags::RegexFlags;

fn regex_flags_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    schemars::json_schema!({
        "type": "string",
        "pattern": "^[ims]*$"
    })
}

#[path = "graders_types/__type_2_matchcount.rs"]
mod __type_2_matchcount;
pub use self::__type_2_matchcount::MatchCount;

fn match_count_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    schemars::json_schema!({
        "type": "integer",
        "minimum": 1
    })
}

#[path = "graders_types/__type_3_graderweight.rs"]
mod __type_3_graderweight;
pub use self::__type_3_graderweight::GraderWeight;

fn grader_weight_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    schemars::json_schema!({
        "type": "number",
        "exclusiveMinimum": 0.0
    })
}

#[path = "graders_types/__type_4_matchcase.rs"]
mod __type_4_matchcase;
pub use self::__type_4_matchcase::MatchCase;

#[path = "graders_types/__type_5_gradetarget.rs"]
mod __type_5_gradetarget;
pub use self::__type_5_gradetarget::GradeTarget;

#[path = "graders_types/__type_6_targetdeclaration.rs"]
mod __type_6_targetdeclaration;
pub use self::__type_6_targetdeclaration::TargetDeclaration;

fn is_default_target(target: &TargetDeclaration) -> bool {
    !target.is_explicit()
}

#[path = "graders_types/__type_7_graderarm.rs"]
mod __type_7_graderarm;
pub use self::__type_7_graderarm::GraderArm;

#[path = "graders_types/__type_8_toolreference.rs"]
mod __type_8_toolreference;
pub use self::__type_8_toolreference::ToolReference;

#[path = "graders_types/__type_9_toolordercheck.rs"]
mod __type_9_toolordercheck;
pub use self::__type_9_toolordercheck::ToolOrderCheck;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
struct DeclaredToolOrderCheck {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 2))]
    tools: Option<Vec<ToolName>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    before: Option<ToolReference>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    after: Option<ToolReference>,
}

#[path = "graders_types/__type_10_baselinereference.rs"]
mod __type_10_baselinereference;
pub use self::__type_10_baselinereference::BaselineReference;

#[path = "graders_types/__type_11_textnormalization.rs"]
mod __type_11_textnormalization;
pub use self::__type_11_textnormalization::TextNormalization;

fn text_normalization_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    schemars::json_schema!({
        "type": "boolean",
        "default": true
    })
}

fn fold_characters(text: &str) -> impl Iterator<Item = char> + '_ {
    text.nfkc().map(|c| match c {
        c if HYPHEN_VARIANTS.contains(&c) => '-',
        c if SINGLE_QUOTE_VARIANTS.contains(&c) => '\'',
        c if DOUBLE_QUOTE_VARIANTS.contains(&c) => '"',
        c => c,
    })
}

fn unchanged_or_owned(original: &str, folded: String) -> Cow<'_, str> {
    if folded == original {
        Cow::Borrowed(original)
    } else {
        Cow::Owned(folded)
    }
}

/// The text a substring grader actually searched, together with what it is
/// called in evidence whenever it is no longer the text as written, since a
/// byte offset only means something against the text it was counted in.
struct ComparedText<'a> {
    text: Cow<'a, str>,
    form: Option<&'static str>,
}

impl<'a> ComparedText<'a> {
    fn of(original: &'a str, normalize: TextNormalization, case: MatchCase) -> Self {
        let folded = normalize.for_search(original);
        let was_folded = folded.as_ref() != original;
        let (text, was_lowered) = match case {
            MatchCase::Sensitive => (folded, false),
            MatchCase::Insensitive => {
                let lowered = folded.to_lowercase();
                let was_lowered = lowered != folded.as_ref();
                (Cow::Owned(lowered), was_lowered)
            }
        };
        let form = match (was_folded, was_lowered) {
            (false, false) => None,
            (true, false) => Some("folded text"),
            (false, true) => Some("lowercased text"),
            (true, true) => Some("folded, lowercased text"),
        };
        Self { text, form }
    }

    fn offset(&self, offset: usize) -> String {
        match self.form {
            Some(form) => format!("byte {offset} of the {form}"),
            None => format!("byte {offset}"),
        }
    }

    fn searched(&self) -> String {
        self.form
            .map(|form| format!(" (searched the {form})"))
            .unwrap_or_default()
    }
}

#[path = "graders_types/__type_12_identifier.rs"]
mod __type_12_identifier;
pub use self::__type_12_identifier::Identifier;

fn identifier_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    schemars::json_schema!({
        "type": "string",
        "minLength": 1,
        "pattern": "^\\S+$"
    })
}

fn is_name_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

#[path = "graders_types/__type_13_occurrencebounds.rs"]
mod __type_13_occurrencebounds;
pub use self::__type_13_occurrencebounds::OccurrenceBounds;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema)]
struct DeclaredOccurrenceBounds {
    #[serde(default = "at_least_one")]
    #[schemars(range(min = 0))]
    min: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 0))]
    max: Option<usize>,
}

fn at_least_one() -> usize {
    1
}

fn case_sensitive() -> MatchCase {
    MatchCase::Sensitive
}

fn is_case_sensitive(case: &MatchCase) -> bool {
    *case == MatchCase::Sensitive
}

#[path = "graders_types/__type_14_toolcallmarkup.rs"]
mod __type_14_toolcallmarkup;
pub use self::__type_14_toolcallmarkup::ToolCallMarkup;

#[path = "graders_types/__type_15_grader.rs"]
mod __type_15_grader;
pub use self::__type_15_grader::Grader;

#[path = "graders_types/__type_16_gradername.rs"]
mod __type_16_gradername;
pub use self::__type_16_gradername::GraderName;

fn grader_name_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    schemars::json_schema!({
        "type": "string",
        "minLength": 1
    })
}

#[path = "graders_types/__type_17_casegrader.rs"]
mod __type_17_casegrader;
pub use self::__type_17_casegrader::CaseGrader;

fn exact_suffix(normalize: TextNormalization) -> &'static str {
    match normalize {
        TextNormalization::Folded => "",
        TextNormalization::Exact => " (unnormalized)",
    }
}

fn is_not_negated(negate: &bool) -> bool {
    !*negate
}

fn default_exists() -> bool {
    true
}

fn is_default_exists(exists: &bool) -> bool {
    *exists == default_exists()
}

fn is_default_arm(arm: &GraderArm) -> bool {
    *arm == GraderArm::default()
}

#[path = "graders_types/__type_18_graderoutcome.rs"]
mod __type_18_graderoutcome;
pub use self::__type_18_graderoutcome::GraderOutcome;

#[path = "graders_types/__type_19_gradeinput.rs"]
mod __type_19_gradeinput;
pub use self::__type_19_gradeinput::GradeInput;

#[path = "graders_types/__type_20_imagemediatype.rs"]
mod __type_20_imagemediatype;
pub use self::__type_20_imagemediatype::ImageMediaType;

#[path = "graders_types/__type_21_unobservabletarget.rs"]
mod __type_21_unobservabletarget;
pub use self::__type_21_unobservabletarget::UnobservableTarget;

#[path = "graders_types/__type_22_targetcontent.rs"]
mod __type_22_targetcontent;
pub use self::__type_22_targetcontent::TargetContent;

/// Walks `dir` for files whose path relative to `base` matches `regex`.
///
/// A file that cannot be read as UTF-8 text is named with its size rather than
/// skipped, because a label with nothing under it reads to a judge as a file the
/// agent left empty, which is a different fact about the run.
fn collect_matching(base: &Path, dir: &Path, regex: &Regex, out: &mut Vec<(String, String)>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_matching(base, &path, regex, out);
            continue;
        }
        let Ok(relative) = path.strip_prefix(base) else {
            continue;
        };
        let relative = relative.to_string_lossy().replace('\\', "/");
        if !regex.is_match(&relative) {
            continue;
        }
        let body = match std::fs::read(&path) {
            Ok(bytes) => match String::from_utf8(bytes) {
                Ok(text) => text,
                Err(e) => format!("<{} bytes that are not UTF-8 text>", e.as_bytes().len()),
            },
            Err(e) => format!("<unreadable: {e}>"),
        };
        out.push((relative, body));
    }
}

fn collect_text(dir: &Path, parts: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_text(&path, parts);
        } else if let Ok(text) = std::fs::read_to_string(&path) {
            parts.push(text);
        }
    }
}

/// Walks each directory in priority order looking for a file whose path,
/// relative to that directory and written with `/` separators, matches the
/// glob's regex. Returns the first match.
fn find_glob_match(searches: &[(&Path, &Regex)], staged: &StagedSkill) -> Option<PathBuf> {
    searches
        .iter()
        .find_map(|(dir, regex)| walk_for_glob_match(dir, dir, regex, staged))
}

fn walk_for_glob_match(base: &Path, dir: &Path, regex: &Regex, staged: &StagedSkill) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if let Some(found) = walk_for_glob_match(base, &path, regex, staged) {
                return Some(found);
            }
        } else if let Ok(relative) = path.strip_prefix(base) {
            let relative = relative.to_string_lossy().replace('\\', "/");
            if staged.planted(&relative) {
                continue;
            }
            if regex.is_match(&relative) {
                return Some(path);
            }
        }
    }
    None
}

pub fn evaluate(grader: &Grader, input: &GradeInput) -> GraderOutcome {
    // Settled before the grader runs, and for every grader rather than inside the
    // arms that happen to read text, because a target this run could never have
    // filled in is not evidence about the agent in either direction: a plain check
    // would fail on it and a negated one would pass, and both would be reporting the
    // harness instead of the skill.
    if let Some(unobservable) = grader.target().and_then(|target| input.unobservable(&target)) {
        return GraderOutcome::Unsupported {
            reason: unobservable.reason().to_string(),
        };
    }

    match grader {
        Grader::Llm { criterion, target } => GraderOutcome::Deferred {
            criterion: criterion.to_string(),
            target: target.clone(),
        },
        Grader::FileExists { path, exists } => {
            let (found, evidence) = match path.as_literal_path() {
                Some(literal) => {
                    let resolved = input.resolve(literal);
                    match std::fs::metadata(&resolved) {
                        Ok(meta) if meta.is_file() => (
                            true,
                            format!("'{}' exists and holds {} bytes", resolved.display(), meta.len()),
                        ),
                        Ok(_) => (false, format!("'{}' exists but is not a file", resolved.display())),
                        Err(e) => (false, format!("'{}' could not be read: {e}", resolved.display())),
                    }
                }
                None => {
                    // The run directory is deliberately not searched, and neither is the
                    // skill this run staged into its workspace. A literal path names one
                    // file and an author who names `transcript.jsonl` meant it, but a glob
                    // is a description, and `timing.json` at the run root or the staged
                    // `SKILL.md` would answer it with a file the agent never wrote.
                    //
                    // The output tree is searched under a pattern that has had any
                    // `outputs/` prefix dropped, since paths taken relative to that tree
                    // do not carry one; the workspace keeps the pattern as written,
                    // because in the layout where the tree sits inside the workspace that
                    // is exactly how the same files read from there.
                    let staged = input.staged_skill();
                    let in_outputs = path.within_outputs().compile();
                    let as_written = path.compile();
                    let searches = [(input.outputs_dir, &in_outputs), (input.workspace_dir, &as_written)];
                    match find_glob_match(&searches, &staged) {
                        Some(matched) => (true, format!("'{}' matches glob '{path}'", matched.display())),
                        None => (false, format!("no file matches glob '{path}'")),
                    }
                }
            };
            GraderOutcome::from_bool(found == *exists, evidence)
        }
        Grader::Regex {
            pattern,
            target,
            negate,
            flags,
            count,
            normalize,
        } => match input.target_content(target) {
            TargetContent::Missing(reason) => GraderOutcome::Failed { evidence: reason },
            TargetContent::Image { .. } => GraderOutcome::Failed {
                evidence: format!("{target} is an image; a pattern can only match text"),
            },
            TargetContent::Text(text) => {
                let folded = normalize.for_pattern(&text);
                let at = match folded.as_ref() == text.as_str() {
                    true => "at byte",
                    false => "at folded-text byte",
                };
                let text = folded;
                let regex = match pattern.compile_normalized(flags, *normalize) {
                    Ok(regex) => regex,
                    Err(e) => {
                        return GraderOutcome::AuthoringError {
                            reason: format!(
                                "pattern /{pattern}/ no longer compiles once folded ({e}); set normalize to false"
                            ),
                        }
                    }
                };
                match count {
                    Some(expected) => {
                        let actual = regex.find_iter(&text).count();
                        let evidence = format!(
                            "{target} matched /{pattern}/{flags} {actual} time(s), expected exactly {expected}"
                        );
                        GraderOutcome::from_bool((actual == expected.get()) != *negate, evidence)
                    }
                    None => {
                        let found = regex.find(&text);
                        let evidence = match &found {
                            Some(m) => format!(
                                "{target} matched /{pattern}/{flags} {at} {}: '{}'",
                                m.start(),
                                m.as_str()
                            ),
                            None => format!("{target} did not match /{pattern}/{flags}"),
                        };
                        GraderOutcome::from_bool(found.is_some() != *negate, evidence)
                    }
                }
            }
        },
        Grader::Contains {
            text,
            target,
            case,
            negate,
            normalize,
        } => match input.target_content(target) {
            TargetContent::Missing(reason) => GraderOutcome::Failed { evidence: reason },
            TargetContent::Image { .. } => GraderOutcome::Failed {
                evidence: format!("{target} is an image; it cannot be searched for text"),
            },
            TargetContent::Text(haystack) => {
                let normalize = normalize.for_needle(text.as_str());
                let searched = ComparedText::of(&haystack, normalize, *case);
                let needle = ComparedText::of(text.as_str(), normalize, *case);
                let found = searched.text.find(needle.text.as_ref());
                let evidence = match found {
                    Some(offset) => format!(
                        "{target} ({} bytes) contains '{text}' at {}",
                        haystack.len(),
                        searched.offset(offset)
                    ),
                    None => format!(
                        "{target} ({} bytes) does not contain '{text}'{}",
                        haystack.len(),
                        searched.searched()
                    ),
                };
                GraderOutcome::from_bool(found.is_some() != *negate, evidence)
            }
        },
        Grader::Identifier {
            identifier,
            target,
            case,
            normalize,
            occurrences,
        } => match input.target_content(target) {
            TargetContent::Missing(reason) => GraderOutcome::Failed { evidence: reason },
            TargetContent::Image { .. } => GraderOutcome::Failed {
                evidence: format!("{target} is an image; it cannot be searched for an identifier"),
            },
            TargetContent::Text(haystack) => {
                let normalize = normalize.for_needle(identifier.as_str());
                let searched = ComparedText::of(&haystack, normalize, *case);
                let needle = ComparedText::of(identifier.as_str(), normalize, *case);
                let found = Identifier::occurrences_in(&needle.text, &searched.text);
                let first = match found.first() {
                    Some(offset) => format!(", first at {}", searched.offset(*offset)),
                    None => searched.searched(),
                };
                GraderOutcome::from_bool(
                    occurrences.admits(found.len()),
                    format!(
                        "{target} names '{identifier}' as a whole token {} time(s){first}, expected {occurrences}",
                        found.len()
                    ),
                )
            }
        },
        Grader::NoFakeToolCalls => match ToolCallMarkup::find_in(input.final_text) {
            None => GraderOutcome::Passed {
                evidence: "final text carries no tool-call markup".to_string(),
            },
            Some(markup) => with_transcript(input, |transcript| {
                let real = transcript.tool_calls().count();
                match real {
                    0 => GraderOutcome::Failed {
                        evidence: format!(
                            "final text carries {markup}, but the run made no real tool call, so the call was written out as text"
                        ),
                    },
                    _ => GraderOutcome::Passed {
                        evidence: format!("final text carries {markup}, and the run made {real} real tool call(s)"),
                    },
                }
            }),
        },
        Grader::ToolUsed {
            tool,
            input_match,
            calls,
        } => with_transcript(input, |transcript| {
            let observed = matching_call_count(transcript, tool, input_match.as_ref());
            let qualifier = input_match.as_ref().map(naming).unwrap_or_default();
            GraderOutcome::from_bool(
                calls.admits(observed),
                format!("'{tool}' was called {observed} time(s){qualifier}, expected {calls}"),
            )
        }),
        Grader::ToolOrder { check } => with_transcript(input, |transcript| match check {
            ToolOrderCheck::Subsequence(tools) => {
                let observed = transcript.tool_sequence();
                let matched = is_subsequence(tools, &observed);
                let rendered = observed.iter().map(|t| t.as_str()).collect::<Vec<_>>().join(", ");
                let verb = if matched { "contains" } else { "does not contain" };
                GraderOutcome::from_bool(
                    matched,
                    format!("observed tool order [{rendered}] {verb} the expected order"),
                )
            }
            ToolOrderCheck::Pair { before, after } => {
                let matched = before_after_holds(transcript, before, after);
                let verb = if matched { "was" } else { "was not" };
                GraderOutcome::from_bool(matched, format!("tool {before} {verb} used before tool {after}"))
            }
        }),
        Grader::SkillUsed { negate } => with_transcript(input, |transcript| {
            let engagement = transcript.skill_engagement();
            match engagement.engaged() {
                Some(engaged) => GraderOutcome::from_bool(engaged != *negate, engagement.describe().to_string()),
                None => GraderOutcome::Unsupported {
                    reason: unobservable_reason(transcript),
                },
            }
        }),
        Grader::ValidJson { target } => {
            let (passed, evidence) = check_json_validity(&input.target_content(target));
            GraderOutcome::from_bool(passed, evidence)
        }
        Grader::Baseline {
            reference,
            criterion,
            target,
        } => {
            let resolved = input.skill_dir.join(reference.as_path());
            match BaselineReference::read(reference, &resolved) {
                Ok(reference) => GraderOutcome::Comparison {
                    criterion: criterion.to_string(),
                    target: target.clone(),
                    reference,
                },
                Err(reason) => GraderOutcome::AuthoringError { reason },
            }
        }
        Grader::SchemaValidation { schema, target } => {
            let schema_path = input.skill_dir.join(schema.as_path());
            match check_schema_validation(&schema_path, &input.target_content(target)) {
                Ok((passed, evidence)) => GraderOutcome::from_bool(passed, evidence),
                Err(e) => GraderOutcome::AuthoringError { reason: e.to_string() },
            }
        }
    }
}

/// Whether a target parses as JSON, shared by the typed `valid_json` grader and the
/// prose sniffer so the two rules can never drift apart.
pub(crate) fn check_json_validity(content: &TargetContent) -> (bool, String) {
    match content {
        TargetContent::Missing(reason) => (false, reason.clone()),
        TargetContent::Image { .. } => (
            false,
            "target is an image; json validity is checked against text".to_string(),
        ),
        TargetContent::Text(text) => match serde_json::from_str::<serde_json::Value>(text) {
            Ok(_) => (true, "parses as valid json".to_string()),
            Err(e) => (
                false,
                format!("invalid json at line {} column {}: {e}", e.line(), e.column()),
            ),
        },
    }
}

/// Whether a target validates against a named JSON Schema document, shared by the
/// typed `schema_validation` grader and the prose sniffer. A schema that cannot be
/// read or is not itself a valid schema is an authoring error, not a failed
/// assertion, so it surfaces as `Err` rather than as `Ok((false, _))`.
///
/// The schema is opened before the target is looked at, and the order is the whole
/// guarantee. Judging the target first means a suite naming a schema that does not
/// exist reports the skill failing for as long as the run happens to produce nothing
/// parseable, and only admits to the typo once the skill starts passing.
pub(crate) fn check_schema_validation(schema_path: &Path, content: &TargetContent) -> Result<(bool, String)> {
    #[cfg(any(feature = "schema-validation", test))]
    {
        let schema_text = std::fs::read_to_string(schema_path).map_err(|e| {
            EvalError::Validation(
                ValidationError::for_field(
                    format!("schema '{}'", schema_path.display()),
                    format!("cannot read: {e}"),
                )
                .into(),
            )
        })?;
        let schema_value: serde_json::Value = serde_json::from_str(&schema_text).map_err(|e| {
            EvalError::Validation(
                ValidationError::for_field(
                    format!("schema '{}'", schema_path.display()),
                    format!("is not valid json: {e}"),
                )
                .into(),
            )
        })?;
        let validator = jsonschema::validator_for(&schema_value).map_err(|e| {
            EvalError::Validation(
                ValidationError::for_field(
                    format!("schema '{}'", schema_path.display()),
                    format!("is not a valid json schema document: {e}"),
                )
                .into(),
            )
        })?;

        let text = match content {
            TargetContent::Missing(reason) => return Ok((false, reason.clone())),
            TargetContent::Image { .. } => {
                return Ok((
                    false,
                    "target is an image; schema validation is checked against text".to_string(),
                ))
            }
            TargetContent::Text(text) => text,
        };
        let target: serde_json::Value = match serde_json::from_str(text) {
            Ok(value) => value,
            Err(e) => {
                return Ok((
                    false,
                    format!("invalid json at line {} column {}: {e}", e.line(), e.column()),
                ))
            }
        };

        let errors: Vec<String> = validator.iter_errors(&target).map(|e| e.to_string()).collect();
        if errors.is_empty() {
            Ok((true, format!("validates against schema '{}'", schema_path.display())))
        } else {
            Ok((
                false,
                format!(
                    "does not validate against schema '{}': {}",
                    schema_path.display(),
                    errors.join("; ")
                ),
            ))
        }
    }

    #[cfg(not(any(feature = "schema-validation", test)))]
    {
        let _ = content;
        Err(EvalError::Validation(
            ValidationError::for_field(
                format!("schema '{}'", schema_path.display()),
                "schema validation requires this build's schema-validation feature",
            )
            .into(),
        ))
    }
}

/// How many of a run's calls to a tool named something the case asked for.
///
/// Without a pattern the count is every call to the tool, which says no more than
/// "some tool ran". The pattern is what makes "`npm test` ran" expressible, and it
/// is tested against the values the call named, one at a time: the paths it was
/// given, the command lines it ran, and the texts it searched for.
///
/// Matching those values rather than the harness's own JSON input is what keeps a
/// case portable. The key a command arrives under, and whether a skill is even
/// reached through a tool call, differ per harness, so a pattern written against
/// one harness's request body would quietly match nothing under another.
fn matching_call_count(
    transcript: &NormalizedTranscript,
    tool: &ToolName,
    input_match: Option<&RegexPattern>,
) -> usize {
    let Some(pattern) = input_match else {
        return transcript.tool_call_count(tool.as_str());
    };
    let matcher = pattern.compile();
    transcript
        .tool_call_inputs()
        .filter(|(called, _)| called.eq_ignore_case(tool.as_str()))
        .filter(|(_, named)| named.iter().any(|value| matcher.is_match(value)))
        .count()
}

fn naming(pattern: &RegexPattern) -> String {
    format!(" with an argument matching /{pattern}/")
}

fn with_transcript(input: &GradeInput, grade: impl FnOnce(&NormalizedTranscript) -> GraderOutcome) -> GraderOutcome {
    let Some(transcript) = input.transcript else {
        return GraderOutcome::Unsupported {
            reason: "no normalized transcript was recorded for this run".to_string(),
        };
    };
    if !transcript.tool_visibility.is_observed() {
        return GraderOutcome::Unsupported {
            reason: unobservable_reason(transcript),
        };
    }
    grade(transcript)
}

fn unobservable_reason(transcript: &NormalizedTranscript) -> String {
    format!(
        "runner '{}' does not expose tool calls in a form trg can read, so this property cannot be graded here",
        transcript.runner
    )
}

fn is_subsequence(expected: &[ToolName], observed: &[&ToolName]) -> bool {
    let mut cursor = observed.iter();
    expected
        .iter()
        .all(|wanted| cursor.any(|seen| seen.eq_ignore_case(wanted.as_str())))
}

fn matches_tool_reference(tool: &ToolName, paths: &[String], reference: &ToolReference) -> bool {
    if !tool.eq_ignore_case(reference.tool().as_str()) {
        return false;
    }
    match reference.input_match() {
        None => true,
        Some(pattern) => {
            let matcher = pattern.compile();
            paths.iter().any(|value| matcher.is_match(value))
        }
    }
}

/// Whether some call matching `before` happened, and some call matching
/// `after` happened later in the run's actual chronological order.
///
/// Only the first `before` match anchors the search: a call cannot count as
/// both halves of the pair at once, but a run that repeats `before` after
/// already satisfying `after` still passes, since the pair asks "did before
/// happen and then after", not "did every before precede every after".
fn before_after_holds(transcript: &NormalizedTranscript, before: &ToolReference, after: &ToolReference) -> bool {
    let mut seen_before = false;
    for (tool, paths) in transcript.tool_call_inputs() {
        if !seen_before && matches_tool_reference(tool, paths, before) {
            seen_before = true;
            continue;
        }
        if seen_before && matches_tool_reference(tool, paths, after) {
            return true;
        }
    }
    false
}

#[cfg(test)]
#[path = "graders_tests.rs"]
mod tests;
