use serde::ser::SerializeStruct;
mod constants;
use super::case_env::CaseEnv;
use super::companion_skills::CompanionSkill;
use super::graders::CaseGrader;
use super::grading::{self, GradingFile};
use super::model_name::{ModelName, ModelSource};
use super::outputs::guess_mime_type;
use super::prompt::StagedSkillDir;
use super::runner::TimingFile;
use super::sampling::AttemptCount;
use super::system_prompt_appendix::SystemPromptAppendix;
use super::tool_grant::ToolGrant;
use super::validation::{ValidationError, ValidationErrors};
use super::workspace_scaffold::WorkspaceScaffold;
use crate::exit_code::ExitCode;
use crate::fs::FileSystem;
use constants::FIXTURE_BINARY_SAMPLE_BYTES;
pub use constants::{DEFAULT_MAX_FIXTURE_BYTES, EVAL_SUITE_DIR_NAME, EVAL_SUITE_MANIFEST_NAME};
use regex::Regex;
use schemars::JsonSchema;
use serde::de::{self, Visitor};
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::path::{Component, Path, PathBuf};
use thiserror::Error;

/// A single path segment naming the directory, under a skill root, that holds a
/// suite's eval manifest or case directories.
///
/// A skill directory is author-supplied, and every reader that wants a suite joins this
/// onto one it did not choose. `PathBuf::join` silently discards the base and returns
/// the joined value outright when handed an absolute path, so an unvalidated name here
/// would let a skill's own manifest point `trg` at an arbitrary path on the operator's
/// machine; a name of `..` or containing a separator reaches just as far with smaller
/// words. Restricting this to one plain segment closes all three at the type rather than
/// asking every join site to remember why.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, JsonSchema)]
#[schemars(schema_with = "eval_dir_name_schema")]
pub struct EvalDirName(String);

fn eval_dir_name_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    schemars::json_schema!({
        "type": "string",
        "minLength": 1,
        "pattern": "^[^/\\\\]+$"
    })
}

impl EvalDirName {
    pub fn parse(value: impl Into<String>) -> std::result::Result<Self, String> {
        let value = value.into();
        if value.is_empty() {
            return Err(
                "eval directory name must not be empty: an empty segment names the skill directory itself, not a directory under it"
                    .to_string(),
            );
        }
        if let Some(separator) = value.chars().find(|c| matches!(c, '/' | '\\')) {
            return Err(format!(
                "eval directory name '{value}' must be a single path segment: '{separator}' names a path, not the one directory this joins onto the skill root"
            ));
        }
        if value == "." || value == ".." {
            return Err(format!(
                "eval directory name '{value}' names no directory of its own: it resolves to the skill directory or its parent instead"
            ));
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Default for EvalDirName {
    fn default() -> Self {
        Self(EVAL_SUITE_DIR_NAME.to_string())
    }
}

impl fmt::Display for EvalDirName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl AsRef<Path> for EvalDirName {
    fn as_ref(&self) -> &Path {
        Path::new(&self.0)
    }
}

impl std::str::FromStr for EvalDirName {
    type Err = String;

    fn from_str(value: &str) -> std::result::Result<Self, Self::Err> {
        Self::parse(value)
    }
}

impl<'de> Deserialize<'de> for EvalDirName {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        Self::parse(value).map_err(de::Error::custom)
    }
}

#[path = "evals_types/__type_1_evalerror.rs"]
mod __type_1_evalerror;
pub use self::__type_1_evalerror::EvalError;

pub type Result<T> = std::result::Result<T, EvalError>;

#[path = "evals_types/__type_2_evalcaseid.rs"]
mod __type_2_evalcaseid;
pub use self::__type_2_evalcaseid::EvalCaseId;

fn eval_case_id_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    schemars::json_schema!({
        "description": "Non-empty string or non-negative integer",
        "oneOf": [
            { "type": "string", "minLength": 1 },
            { "type": "integer", "minimum": 0 }
        ]
    })
}

#[path = "evals_types/__type_3_nonemptystring.rs"]
mod __type_3_nonemptystring;
pub use self::__type_3_nonemptystring::NonEmptyString;

fn non_empty_string_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    schemars::json_schema!({
        "type": "string",
        "minLength": 1
    })
}

/// Rejects an absolute path or one that escapes the directory it is declared
/// relative to, shared by every value object that names a path a case must
/// not be able to point outside the skill it belongs to.
pub(crate) fn validate_relative_path(noun: &str, value: &str) -> std::result::Result<(), String> {
    if value.trim().is_empty() {
        return Err(format!("{noun} must not be empty"));
    }
    let path = Path::new(value);
    if path.is_absolute() {
        return Err(format!("{noun} '{value}' must be relative to the skill directory"));
    }
    if !path
        .components()
        .all(|component| matches!(component, Component::CurDir | Component::Normal(_)))
    {
        return Err(format!("{noun} '{value}' must stay inside the skill directory"));
    }
    Ok(())
}

#[path = "evals_types/__type_4_relativeskillpath.rs"]
mod __type_4_relativeskillpath;
pub use self::__type_4_relativeskillpath::RelativeSkillPath;

#[path = "evals_types/__type_5_globpattern.rs"]
mod __type_5_globpattern;
pub use self::__type_5_globpattern::GlobPattern;

/// Drops the `./` segments `validate_relative_path` allows, so a pattern has one
/// spelling by the time it is compiled. The walk that a glob is matched against
/// yields paths relative to a directory, which never carry a `./` prefix, and a
/// dot compiled as the literal it is would quietly match nothing at all.
fn normalize_glob(value: &str) -> String {
    Path::new(value)
        .components()
        .filter_map(|component| match component {
            Component::Normal(part) => Some(part.to_string_lossy()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// Translates the supported glob dialect (`*`, `**`, `?`) into a regex
/// fragment. `*` stays within a path segment, `**/` consumes zero or more
/// whole segments, a bare `**` matches anything (including `/`), and `?`
/// matches one character other than `/`. Everything else is escaped literally.
fn glob_to_regex_source(glob: &str) -> String {
    let mut out = String::new();
    let mut chars = glob.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '*' if chars.peek() == Some(&'*') => {
                chars.next();
                if chars.peek() == Some(&'/') {
                    chars.next();
                    out.push_str("(?:.*/)?");
                } else {
                    out.push_str(".*");
                }
            }
            '*' => out.push_str("[^/]*"),
            '?' => out.push_str("[^/]"),
            other => out.push_str(&regex::escape(&other.to_string())),
        }
    }
    out
}

#[path = "evals_types/__type_6_fixturemutability.rs"]
mod __type_6_fixturemutability;
pub use self::__type_6_fixturemutability::FixtureMutability;

#[path = "evals_types/__type_7_evalfixture.rs"]
mod __type_7_evalfixture;
pub use self::__type_7_evalfixture::EvalFixture;

fn eval_fixture_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    schemars::json_schema!({
        "description": "A fixture path, or an object naming its path and mutability",
        "oneOf": [
            { "type": "string", "minLength": 1 },
            {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "minLength": 1 },
                    "mode": { "type": "string", "enum": ["writable", "read_only"] }
                },
                "required": ["path"],
                "additionalProperties": false
            }
        ]
    })
}

#[path = "evals_types/__type_8_conversationhistory.rs"]
mod __type_8_conversationhistory;
pub use self::__type_8_conversationhistory::ConversationHistory;

#[path = "evals_types/__type_9_evalpriority.rs"]
mod __type_9_evalpriority;
pub use self::__type_9_evalpriority::EvalPriority;

#[path = "evals_types/__type_10_evalsplit.rs"]
mod __type_10_evalsplit;
pub use self::__type_10_evalsplit::EvalSplit;

#[path = "evals_types/__type_11_skilldisclosure.rs"]
mod __type_11_skilldisclosure;
pub use self::__type_11_skilldisclosure::SkillDisclosure;

fn is_announced(disclosure: &SkillDisclosure) -> bool {
    disclosure.announces_the_skill()
}

#[path = "evals_types/__type_12_evalsuite.rs"]
mod __type_12_evalsuite;
pub use self::__type_12_evalsuite::EvalSuite;

#[path = "evals_types/__type_13_evalcase.rs"]
mod __type_13_evalcase;
pub use self::__type_13_evalcase::EvalCase;

pub fn parse_eval_suite(content: &str) -> Result<EvalSuite> {
    let value: serde_json::Value = serde_json::from_str(content)?;
    serde_json::from_value(value).map_err(EvalError::from)
}

pub fn effective_timeout_secs(case: &EvalCase, global_timeout_secs: Option<u64>) -> Option<u64> {
    case.timeout_secs.map(u64::from).or(global_timeout_secs)
}

/// How many draws a run of this case takes, once the case's own count and the operator's
/// `--attempts` are combined.
///
/// The operator wins when they said anything at all, which is why `operator_attempts` is
/// optional rather than defaulted at the CLI: a count defaulted there is indistinguishable
/// from one an operator typed, and a case pinning five draws would then silently override
/// an operator asking for one.
pub fn effective_attempts(case: &EvalCase, operator_attempts: Option<AttemptCount>) -> AttemptCount {
    operator_attempts
        .or(case.attempts)
        .unwrap_or_else(AttemptCount::recommended)
}

/// The model a run of this case executes under, once the case's own choice and the
/// operator's `--runner-model` are combined.
pub fn effective_model<'a>(case: &'a EvalCase, global_model: Option<&'a ModelName>) -> Option<&'a ModelName> {
    case.model.as_ref().or(global_model)
}

/// Where `effective_model` obtained its answer, for a run to record alongside the model
/// itself.
pub fn effective_model_source(case: &EvalCase, global_model: Option<&ModelName>) -> ModelSource {
    if case.model.is_some() {
        ModelSource::Case
    } else if global_model.is_some() {
        ModelSource::RunnerFlag
    } else {
        ModelSource::RunnerDefault
    }
}

fn deserialize_evals<'de, D>(deserializer: D) -> std::result::Result<Vec<EvalCase>, D::Error>
where
    D: Deserializer<'de>,
{
    let raw: Vec<serde_json::Value> = Vec::deserialize(deserializer)?;
    let mut evals = Vec::with_capacity(raw.len());
    for (index, case) in raw.into_iter().enumerate() {
        evals.push(
            serde_json::from_value::<EvalCase>(case)
                .map_err(|error| de::Error::custom(format!("evals[{index}]: {error}")))?,
        );
    }
    if evals.is_empty() {
        return Err(de::Error::custom("evals must contain at least one test case"));
    }
    let mut seen = HashSet::new();
    for eval in &evals {
        if !seen.insert(eval.id.as_str()) {
            return Err(de::Error::custom(format!("evals contains duplicate id '{}'", eval.id)));
        }
        if !eval.companion_skills.is_empty() && eval.skill_disclosure.announces_the_skill() {
            return Err(de::Error::custom(format!(
                "evals id '{}' declares companion_skills ({}), but its prompt announces the skill and the directory it is staged in, so there is no routing decision left for a distractor to sit in front of; set \"skill_disclosure\": \"{}\" or drop the companions",
                eval.id,
                eval.companion_skills
                    .iter()
                    .map(|companion| format!("'{companion}'"))
                    .collect::<Vec<_>>()
                    .join(", "),
                SkillDisclosure::Unannounced.as_str()
            )));
        }
    }
    Ok(evals)
}

fn deserialize_case_graders<'de, D>(deserializer: D) -> std::result::Result<Vec<CaseGrader>, D::Error>
where
    D: Deserializer<'de>,
{
    let graders = Vec::<CaseGrader>::deserialize(deserializer)?;
    let mut seen = HashSet::new();
    for declared in &graders {
        if let Some(name) = &declared.name {
            if !seen.insert(name.as_str()) {
                return Err(de::Error::custom(format!("graders contains duplicate name '{name}'")));
            }
        }
    }
    Ok(graders)
}

#[path = "evals_types/__type_14_evalcheckoptions.rs"]
mod __type_14_evalcheckoptions;
pub use self::__type_14_evalcheckoptions::EvalCheckOptions;

#[path = "evals_types/__type_15_evallintoptions.rs"]
mod __type_15_evallintoptions;
pub use self::__type_15_evallintoptions::EvalLintOptions;

#[path = "evals_types/__type_16_evallintwarning.rs"]
mod __type_16_evallintwarning;
pub use self::__type_16_evallintwarning::EvalLintWarning;

#[path = "evals_types/__type_17_evalcheckreport.rs"]
mod __type_17_evalcheckreport;
pub use self::__type_17_evalcheckreport::EvalCheckReport;

#[path = "evals_types/__type_18_workspacecheckoptions.rs"]
mod __type_18_workspacecheckoptions;
pub use self::__type_18_workspacecheckoptions::WorkspaceCheckOptions;

#[path = "evals_types/__type_19_workspacecheckreport.rs"]
mod __type_19_workspacecheckreport;
pub use self::__type_19_workspacecheckreport::WorkspaceCheckReport;

pub fn load_eval_suite(fs: &impl FileSystem, skill_path: &Path, eval_dir: &EvalDirName) -> Result<EvalSuite> {
    super::case_directories::resolve_eval_suite(fs, skill_path, eval_dir).map(|compiled| compiled.suite)
}

pub fn eval_manifest_scaffold_json(skill_name: &str) -> String {
    let skill_name_json = serde_json::to_string(skill_name).expect("string serialization to JSON is infallible");
    format!(
        r#"{{
  "skill_name": {skill_name_json},
  "evals": [
    {{
      "id": "produces-a-summary",
      "prompt": "Summarize the sample task using the skill guidance and write the result to outputs/summary.md with a top-level Markdown heading.",
      "expected_output": "outputs/summary.md exists and opens with a top-level Markdown heading.",
      "files": [],
      "graders": [
        {{ "type": "file_exists", "path": "summary.md" }},
        {{
          "type": "regex",
          "pattern": "^#[ \\t]+\\S",
          "target": {{ "file": "summary.md" }}
        }},
        {{
          "type": "contains",
          "text": "TODO",
          "target": {{ "file": "summary.md" }},
          "negate": true
        }}
      ]
    }},
    {{
      "id": "triggers-the-skill",
      "prompt": "Replace this with the request a user would make in their own words for the work this skill does, mentioning neither the skill nor where it lives.",
      "expected_output": "The run finds the skill and follows it rather than improvising.",
      "files": [],
      "tags": ["triggering"],
      "skill_disclosure": "unannounced",
      "graders": [
        {{ "type": "skill_used" }}
      ]
    }}
  ]
}}"#
    )
}

pub fn scaffold_eval_suite(skill_name: &str) -> EvalSuite {
    parse_eval_suite(&eval_manifest_scaffold_json(skill_name)).expect("scaffold manifest must parse")
}

pub fn write_eval_suite(
    fs: &impl FileSystem,
    skill_path: &Path,
    eval_dir: &EvalDirName,
    suite: &EvalSuite,
) -> Result<()> {
    let suite_path = skill_path.join(eval_dir.as_str()).join(EVAL_SUITE_MANIFEST_NAME);
    let json = serde_json::to_string_pretty(suite)?;
    fs.write(&suite_path, &json)?;
    Ok(())
}

pub fn write_eval_manifest_scaffold(
    fs: &impl FileSystem,
    skill_path: &Path,
    eval_dir: &EvalDirName,
    skill_name: &str,
) -> Result<()> {
    let suite_path = skill_path.join(eval_dir.as_str()).join(EVAL_SUITE_MANIFEST_NAME);
    fs.write(&suite_path, &eval_manifest_scaffold_json(skill_name))?;
    Ok(())
}

pub fn lint_eval_suite(suite: &EvalSuite, options: EvalLintOptions) -> Vec<EvalLintWarning> {
    let mut warnings = Vec::new();

    for eval in &suite.evals {
        let eval_id = eval.id.as_str().to_string();

        if eval.prompt.as_str().len() < 20 {
            warnings.push(EvalLintWarning {
                eval_id: eval_id.clone(),
                message: "prompt is too vague (shorter than 20 characters)".to_string(),
            });
        }

        if eval.expected_output.as_str().len() < 10 {
            warnings.push(EvalLintWarning {
                eval_id: eval_id.clone(),
                message: "expected_output is too generic (shorter than 10 characters)".to_string(),
            });
        }

        if !eval.files.is_empty() && !eval.prompt.as_str().contains('/') {
            warnings.push(EvalLintWarning {
                eval_id: eval_id.clone(),
                message: "fixture files are present but the prompt does not reference a file path".to_string(),
            });
        }

        let mut seen_files = HashSet::new();
        for file in &eval.files {
            if !seen_files.insert(file.as_str()) {
                warnings.push(EvalLintWarning {
                    eval_id: eval_id.clone(),
                    message: format!("duplicate fixture path '{}'", file),
                });
            }
        }

        if eval.checks_skill_engagement() && eval.skill_disclosure.announces_the_skill() {
            warnings.push(EvalLintWarning {
                eval_id: eval_id.clone(),
                message: format!(
                    "the case checks whether the run reaches for the skill, but the prompt names the skill and its directory; set \"skill_disclosure\": \"{}\" to leave the routing decision to the run",
                    SkillDisclosure::Unannounced.as_str()
                ),
            });
        }

        if !options.allow_empty_graders && !eval.has_checks() {
            warnings.push(EvalLintWarning {
                eval_id,
                message: "no graders are declared".to_string(),
            });
        }
    }

    if !suite.evals.is_empty() && !suite.evals.iter().any(|eval| eval.split == EvalSplit::Test) {
        warnings.push(EvalLintWarning {
            eval_id: suite.skill_name.as_str().to_string(),
            message:
                "no case declares \"split\": \"test\"; every overfitting check depends on a held-out case existing"
                    .to_string(),
        });
    }

    warnings
}

pub fn lint_eval_suite_fixtures(
    fs: &impl FileSystem,
    skill_path: &Path,
    suite: &EvalSuite,
    options: EvalLintOptions,
) -> Vec<EvalLintWarning> {
    let mut warnings = lint_eval_suite(suite, options);

    for eval in &suite.evals {
        let eval_id = eval.id.as_str().to_string();
        warnings.extend(lint_fixture_files(
            fs,
            skill_path,
            &eval_id,
            &eval.files,
            options.max_fixture_bytes,
        ));
    }

    warnings
}

fn effective_max_fixture_bytes(max_fixture_bytes: Option<u64>) -> u64 {
    max_fixture_bytes.unwrap_or(DEFAULT_MAX_FIXTURE_BYTES)
}

fn lint_fixture_files(
    fs: &impl FileSystem,
    skill_path: &Path,
    eval_id: &str,
    files: &[EvalFixture],
    max_fixture_bytes: Option<u64>,
) -> Vec<EvalLintWarning> {
    let limit = effective_max_fixture_bytes(max_fixture_bytes);
    let mut warnings = Vec::new();

    for file in files {
        let full_path = skill_path.join(file.as_path());
        if !fs.is_file(&full_path) {
            continue;
        }

        let Ok(bytes) = fs.read_bytes(&full_path) else {
            continue;
        };

        if bytes.len() as u64 > limit {
            warnings.push(EvalLintWarning {
                eval_id: eval_id.to_string(),
                message: format!(
                    "fixture '{}' is {} bytes (exceeds {} byte limit)",
                    file,
                    bytes.len(),
                    limit
                ),
            });
        }

        if is_probably_binary_fixture(&full_path, &bytes) {
            warnings.push(EvalLintWarning {
                eval_id: eval_id.to_string(),
                message: format!(
                    "fixture '{}' appears to be binary; runners and graders may not handle it well",
                    file
                ),
            });
        }
    }

    warnings
}

pub fn is_probably_binary_fixture(path: &Path, bytes: &[u8]) -> bool {
    let sample = &bytes[..bytes.len().min(FIXTURE_BINARY_SAMPLE_BYTES)];
    if sample.contains(&0) {
        return true;
    }

    if let Some(mime) = guess_mime_type(path) {
        return !(mime.starts_with("text/")
            || matches!(
                mime.as_str(),
                "application/json" | "application/xml" | "application/yaml" | "application/x-ndjson"
            ));
    }

    std::str::from_utf8(sample).is_err()
}

pub fn missing_expected_output_warnings(eval: &EvalCase, outputs_dir: &Path) -> Vec<String> {
    let Some(expected_files) = eval.expected_output_files.as_ref() else {
        return Vec::new();
    };

    expected_files
        .iter()
        .filter(|relative| !outputs_dir.join(relative).is_file())
        .map(|relative| format!("expected output file '{}' is missing under outputs/", relative))
        .collect()
}

#[cfg_attr(
    dylint_lib = "trogon_dylint_lints",
    expect(
        debug_remnants,
        reason = "This function renders the CLI response or an operator action on its designated stream; tracing must not replace that output"
    )
)]
pub fn print_eval_lint_warnings(warnings: &[EvalLintWarning]) {
    for warning in warnings {
        eprintln!("eval lint warning ({}): {}", warning.eval_id, warning.message);
    }
}

pub fn check_eval_suite(
    fs: &impl FileSystem,
    skill_path: &Path,
    eval_dir: &EvalDirName,
    expected_skill_name: &str,
    options: EvalCheckOptions,
) -> Result<EvalCheckReport> {
    let suite = super::case_directories::resolve_eval_suite(fs, skill_path, eval_dir)?.suite;

    let mut errors = ValidationErrors::new();
    let mut file_count = 0;

    if suite.skill_name.as_str() != expected_skill_name {
        errors.push(ValidationError::for_field(
            "skill_name",
            format!(
                "'{}' must match skill frontmatter name '{}'",
                suite.skill_name, expected_skill_name
            ),
        ));
    }

    for eval in &suite.evals {
        let label = format!("evals id '{}'", eval.id);

        if options.require_graders && !eval.has_checks() {
            errors.push(ValidationError::for_field(
                label.clone(),
                "must define at least one grader",
            ));
        }

        for file in &eval.files {
            file_count += 1;
            let full_path = skill_path.join(file.as_path());
            if !fs.exists(&full_path) {
                errors.push(ValidationError::for_field(
                    format!("{}.files", label),
                    format!("path '{}' does not exist", full_path.display()),
                ));
                continue;
            }

            if fs.is_file(&full_path) {
                let limit = effective_max_fixture_bytes(options.max_fixture_bytes);
                match fs.read_bytes(&full_path) {
                    Ok(bytes) if bytes.len() as u64 > limit => {
                        errors.push(ValidationError::for_field(
                            format!("{}.files", label),
                            format!(
                                "path '{}' is {} bytes (exceeds {} byte limit)",
                                full_path.display(),
                                bytes.len(),
                                limit
                            ),
                        ));
                    }
                    Err(source) => {
                        errors.push(ValidationError::for_field(
                            format!("{}.files", label),
                            format!("path '{}': {source}", full_path.display()),
                        ));
                    }
                    Ok(_) => {}
                }
            }
        }

        if let Err(failure) = super::companion_skills::resolve_companions(
            fs,
            skill_path,
            &eval.companion_skills,
            &[StagedSkillDir::companion(expected_skill_name)],
        ) {
            errors.push(ValidationError::for_field(
                format!("{}.companion_skills", label),
                failure.to_string(),
            ));
        }
    }

    if !errors.is_empty() {
        return Err(EvalError::Validation(errors));
    }

    Ok(EvalCheckReport {
        skill_name: suite.skill_name.as_str().to_string(),
        eval_count: suite.evals.len(),
        file_count,
        workspace: None,
    })
}

pub fn check_workspace(workspace_path: &Path, options: WorkspaceCheckOptions) -> Result<WorkspaceCheckReport> {
    if !workspace_path.exists() {
        return Err(EvalError::Validation(
            ValidationError::for_field(format!("workspace '{}'", workspace_path.display()), "does not exist").into(),
        ));
    }

    if !workspace_path.is_dir() {
        return Err(EvalError::Validation(
            ValidationError::for_field(
                format!("workspace '{}'", workspace_path.display()),
                "must be a directory",
            )
            .into(),
        ));
    }

    let search_root = ArtifactSearchRoot::for_workspace(workspace_path);
    let mut grading_files = Vec::new();
    let mut timing_files = Vec::new();
    collect_named_files(search_root.as_path(), "grading.json", &mut grading_files)?;
    collect_named_files(search_root.as_path(), "timing.json", &mut timing_files)?;

    let mut errors = ValidationErrors::new();
    let mut assertion_results = 0;
    let mut passed_assertions = 0;
    let mut failed_assertions = 0;
    let mut unsupported_assertions = 0;
    let mut excluded_assertions = 0;
    let mut ungraded_assertions = 0;

    if options.require_grading && grading_files.is_empty() {
        errors.push(ValidationError::for_field(
            format!("workspace '{}'", workspace_path.display()),
            "must contain at least one grading.json",
        ));
    }

    for grading_path in &grading_files {
        let grading = read_grading_file(grading_path)?;
        validate_grading_file(grading_path, &grading, options, &mut errors);

        let counts = grading::GradingCounts::tally(&grading.assertion_results);
        assertion_results += counts.scored();
        passed_assertions += counts.passed;
        failed_assertions += counts.failed;
        unsupported_assertions += counts.unsupported;
        excluded_assertions += counts.excluded;
        ungraded_assertions += counts.ungraded;
    }

    for timing_path in &timing_files {
        let timing = read_timing_file(timing_path)?;
        validate_timing_file(timing_path, &timing, &mut errors);
    }

    if !errors.is_empty() {
        return Err(EvalError::Validation(errors));
    }

    let pass_rate = if assertion_results == 0 {
        None
    } else {
        Some(passed_assertions as f64 / assertion_results as f64)
    };

    Ok(WorkspaceCheckReport {
        grading_files: grading_files.len(),
        timing_files: timing_files.len(),
        assertion_results,
        passed_assertions,
        failed_assertions,
        unsupported_assertions,
        excluded_assertions,
        ungraded_assertions,
        pass_rate,
    })
}

fn validate_non_empty(value: &str, field: &str, errors: &mut ValidationErrors) {
    if value.trim().is_empty() {
        errors.push(ValidationError::for_field(field, "must be a non-empty string"));
    }
}

#[path = "evals_types/__type_20_artifactsearchroot.rs"]
mod __type_20_artifactsearchroot;
pub use self::__type_20_artifactsearchroot::ArtifactSearchRoot;

pub fn collect_named_files(root: &Path, file_name: &str, matches: &mut Vec<PathBuf>) -> std::io::Result<()> {
    walk_named_files(root, file_name, matches)?;
    matches.sort();
    Ok(())
}

fn walk_named_files(root: &Path, file_name: &str, matches: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(root)? {
        let entry = entry?;
        let path = entry.path();
        let file_type = entry.file_type()?;

        if file_type.is_dir() {
            walk_named_files(&path, file_name, matches)?;
        } else if file_type.is_file() && path.file_name().and_then(|name| name.to_str()) == Some(file_name) {
            matches.push(path);
        }
    }

    Ok(())
}

fn read_grading_file(path: &Path) -> Result<GradingFile> {
    let content = std::fs::read_to_string(path)?;
    Ok(serde_json::from_str(&content)?)
}

fn read_timing_file(path: &Path) -> Result<TimingFile> {
    let content = std::fs::read_to_string(path)?;
    Ok(serde_json::from_str(&content)?)
}

fn validate_grading_file(
    path: &Path,
    grading: &GradingFile,
    options: WorkspaceCheckOptions,
    errors: &mut ValidationErrors,
) {
    let file_label = path.display().to_string();

    if grading.assertion_results.is_empty() {
        errors.push(ValidationError::for_field(
            format!("{} assertion_results", file_label),
            "must contain at least one result",
        ));
    }

    let counts = grading::GradingCounts::tally(&grading.assertion_results);
    let passed = counts.passed;
    let failed = counts.failed;

    for (index, result) in grading.assertion_results.iter().enumerate() {
        validate_non_empty(
            &result.assertion,
            &format!("{} assertion_results[{index}].assertion", file_label),
            errors,
        );
        validate_non_empty(
            &result.evidence,
            &format!("{} assertion_results[{index}].evidence", file_label),
            errors,
        );
        if result.passed && result.is_scored() && grading::evidence_is_trivial(&result.assertion, &result.evidence) {
            errors.push(ValidationError::for_field(
                format!("{} assertion_results[{index}].evidence", file_label),
                "passed assertions must include non-trivial evidence",
            ));
        }
    }

    if grading.summary.passed != passed {
        errors.push(ValidationError::for_field(
            format!("{} summary.passed", file_label),
            format!(
                "{} does not match {} passed assertion results",
                grading.summary.passed, passed
            ),
        ));
    }

    if grading.summary.failed != failed {
        errors.push(ValidationError::for_field(
            format!("{} summary.failed", file_label),
            format!(
                "{} does not match {} failed assertion results",
                grading.summary.failed, failed
            ),
        ));
    }

    if grading.summary.total != grading.assertion_results.len() {
        errors.push(ValidationError::for_field(
            format!("{} summary.total", file_label),
            format!(
                "{} does not match {} assertion results",
                grading.summary.total,
                grading.assertion_results.len()
            ),
        ));
    }

    if grading.summary.unsupported != counts.unsupported {
        errors.push(ValidationError::for_field(
            format!("{} summary.unsupported", file_label),
            format!(
                "{} does not match {} unsupported assertion results",
                grading.summary.unsupported, counts.unsupported
            ),
        ));
    }

    if grading.summary.excluded != counts.excluded {
        errors.push(ValidationError::for_field(
            format!("{} summary.excluded", file_label),
            format!(
                "{} does not match {} excluded assertion results",
                grading.summary.excluded, counts.excluded
            ),
        ));
    }

    if grading.summary.ungraded != counts.ungraded {
        errors.push(ValidationError::for_field(
            format!("{} summary.ungraded", file_label),
            format!(
                "{} does not match {} ungraded assertion results",
                grading.summary.ungraded, counts.ungraded
            ),
        ));
    }

    if !grading::pass_rate_matches(grading.summary.pass_rate, counts.pass_rate()) {
        errors.push(ValidationError::for_field(
            format!("{} summary.pass_rate", file_label),
            format!(
                "{} does not match computed pass rate {}",
                grading::describe_pass_rate(grading.summary.pass_rate),
                grading::describe_pass_rate(counts.pass_rate())
            ),
        ));
    }

    if options.fail_on_failed_assertions && failed > 0 {
        errors.push(ValidationError::for_field(
            file_label,
            format!("has {} failed assertion result(s)", failed),
        ));
    }
}

fn validate_timing_file(path: &Path, timing: &TimingFile, errors: &mut ValidationErrors) {
    let file_label = path.display().to_string();

    if matches!(timing.total_tokens, Some(0)) {
        errors.push(ValidationError::for_field(
            format!("{} total_tokens", file_label),
            "must be greater than zero when present",
        ));
    }

    if timing.duration_ms == 0 {
        errors.push(ValidationError::for_field(
            format!("{} duration_ms", file_label),
            "must be greater than zero",
        ));
    }
}

#[cfg(test)]
mod tests;
