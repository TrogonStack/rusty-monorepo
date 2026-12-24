mod constants;
pub use constants::RUN_STATUS_SKIPPED;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use chrono::{SecondsFormat, Utc};
use schemars::JsonSchema;
use serde::de::{self, Deserializer};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::fs::FileSystem;

use super::budget::{PassSpend, RunCost, FAILURE_KIND_BUDGET};
use super::cache::RunCacheInfo;
use super::case_directories::{resolve_eval_suite, EvalSource};
use super::case_selection::{CaseSelection, CaseSelectionRecord, DeclaredEvalCase};
use super::evals::{effective_attempts, EvalDirName, EvalError, EvalPriority, EvalSplit, EvalSuite, Result};
use super::feedback::{
    collect_improvement_feedback, feedback_path_for_run, load_run_feedback_entries, summarize_feedback,
    FeedbackDocument, HumanFeedbackSummary, ImprovementFeedbackRecord,
};
use super::judge::JudgeProvider;
use super::judge_votes::JudgeVotes;
use super::layout::{ensure_iteration_available, slugs_for_suite, write_docs_mirror_layout};
use super::model_name::{ModelName, ModelSource};
use super::outputs::OUTPUTS_DIR;
use super::permission_outcome::PermissionOutcome;
use super::proportion::ScoredRate;
use super::runner::capabilities::HarnessControl;
use super::runner::{Runner, TelemetryForwarding, FAILURE_KIND_UNSUPPORTED};
use super::sampling::AttemptCount;
use super::span_reference::SpanReference;
use super::tool_grant::ToolGrant;
use super::transcript_metrics::TranscriptMetrics;
use super::validation::ValidationError;

#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    clap::ValueEnum,
    Serialize,
    Deserialize,
    JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum SkillStaging {
    /// Stage one symlink per entry, pointing into the live skill directory.
    ///
    /// A staged symlink names where it came from, so a run that reads it learns
    /// the skill's real location and can reach the eval suite sitting next to
    /// it. Cheap, and only as private as the tree it points into.
    #[value(name = "symlink")]
    Symlink,
    /// Copy the skill's entries into the workspace, so every path a run can
    /// follow stays inside the workspace.
    #[default]
    #[value(name = "copy")]
    Copy,
}

impl SkillStaging {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Symlink => "symlink",
            Self::Copy => "copy",
        }
    }

    /// Whether a run staged this way is unable to reach the eval suite.
    ///
    /// Leaving the suite out of the staged directory only puts it out of reach when every
    /// path the run can follow stays inside the workspace. A symlink names its target, so
    /// a run that reads one staged link learns where the skill really lives, and the suite
    /// sits one directory up from there. Under symlink staging the filtering hides the
    /// answer key from a listing rather than withholding it.
    pub fn withholds_the_answer_key(self) -> bool {
        match self {
            Self::Symlink => false,
            Self::Copy => true,
        }
    }
}

#[path = "report_types/__type_1_environmentpolicy.rs"]
mod __type_1_environmentpolicy;
pub use self::__type_1_environmentpolicy::EnvironmentPolicy;

#[path = "report_types/__type_2_permissiongrant.rs"]
mod __type_2_permissiongrant;
pub use self::__type_2_permissiongrant::PermissionGrant;

#[path = "report_types/__type_3_scenariokind.rs"]
mod __type_3_scenariokind;
pub use self::__type_3_scenariokind::ScenarioKind;

#[path = "report_types/__type_4_buildreportoptions.rs"]
mod __type_4_buildreportoptions;
pub use self::__type_4_buildreportoptions::BuildReportOptions;

#[path = "report_types/__type_5_reportbundle.rs"]
mod __type_5_reportbundle;
pub use self::__type_5_reportbundle::ReportBundle;

#[path = "report_types/__type_6_reportdocument.rs"]
mod __type_6_reportdocument;
pub use self::__type_6_reportdocument::ReportDocument;

#[path = "report_types/__type_7_budgetreport.rs"]
mod __type_7_budgetreport;
pub use self::__type_7_budgetreport::BudgetReport;

#[path = "report_types/__type_8_reportsection.rs"]
mod __type_8_reportsection;
pub use self::__type_8_reportsection::ReportSection;

#[path = "report_types/__type_9_producersection.rs"]
mod __type_9_producersection;
pub use self::__type_9_producersection::ProducerSection;

#[path = "report_types/__type_10_cisection.rs"]
mod __type_10_cisection;
pub use self::__type_10_cisection::CiSection;

#[path = "report_types/__type_11_suitesection.rs"]
mod __type_11_suitesection;
pub use self::__type_11_suitesection::SuiteSection;

#[path = "report_types/__type_12_dimensionssection.rs"]
mod __type_12_dimensionssection;
pub use self::__type_12_dimensionssection::DimensionsSection;

#[path = "report_types/__type_13_gradingstrategy.rs"]
mod __type_13_gradingstrategy;
pub use self::__type_13_gradingstrategy::GradingStrategy;

#[path = "report_types/__type_14_judgesettings.rs"]
mod __type_14_judgesettings;
pub use self::__type_14_judgesettings::JudgeSettings;

#[path = "report_types/__type_15_graderchoice.rs"]
mod __type_15_graderchoice;
pub use self::__type_15_graderchoice::GraderChoice;

#[path = "report_types/__type_16_evalcasedimension.rs"]
mod __type_16_evalcasedimension;
pub use self::__type_16_evalcasedimension::EvalCaseDimension;

#[path = "report_types/__type_17_assertiondimension.rs"]
mod __type_17_assertiondimension;
pub use self::__type_17_assertiondimension::AssertionDimension;

#[path = "report_types/__type_18_skillrevisiondimension.rs"]
mod __type_18_skillrevisiondimension;
pub use self::__type_18_skillrevisiondimension::SkillRevisionDimension;

#[path = "report_types/__type_19_modelcapturestatus.rs"]
mod __type_19_modelcapturestatus;
pub use self::__type_19_modelcapturestatus::ModelCaptureStatus;

#[path = "report_types/__type_20_modelconfigdimension.rs"]
mod __type_20_modelconfigdimension;
pub use self::__type_20_modelconfigdimension::ModelConfigDimension;

#[path = "report_types/__type_21_scenariodimension.rs"]
mod __type_21_scenariodimension;
pub use self::__type_21_scenariodimension::ScenarioDimension;

#[path = "report_types/__type_22_runrecord.rs"]
mod __type_22_runrecord;
pub use self::__type_22_runrecord::RunRecord;

fn default_runner_invocations() -> u32 {
    1
}

fn forwarding_is_off(forwarding: &TelemetryForwarding) -> bool {
    matches!(forwarding, TelemetryForwarding::Off)
}

fn environment_before_it_was_recorded() -> EnvironmentPolicy {
    EnvironmentPolicy::Scrubbed
}

#[path = "report_types/__type_23_runnotstarted.rs"]
mod __type_23_runnotstarted;
pub use self::__type_23_runnotstarted::RunNotStarted;

/// The failure kinds a run carries when trg decided not to invoke the harness.
///
/// Every one of them is derived from a `RunNotStarted` variant, so the set a reader tests
/// against and the set a writer can produce are the same set: a new reason to stop a run
/// early cannot be reported without every reader recognizing it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NotStartedKind {
    CostCeiling,
    UnsupportedControl,
}

impl NotStartedKind {
    const ALL: [Self; 2] = [Self::CostCeiling, Self::UnsupportedControl];

    fn as_str(self) -> &'static str {
        match self {
            Self::CostCeiling => FAILURE_KIND_BUDGET,
            Self::UnsupportedControl => FAILURE_KIND_UNSUPPORTED,
        }
    }

    fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == value)
    }
}

#[path = "report_types/__type_24_skillintegrityreport.rs"]
mod __type_24_skillintegrityreport;
pub use self::__type_24_skillintegrityreport::SkillIntegrityReport;

#[path = "report_types/__type_25_runpaths.rs"]
mod __type_25_runpaths;
pub use self::__type_25_runpaths::RunPaths;

#[path = "report_types/__type_26_cachetokens.rs"]
mod __type_26_cachetokens;
pub use self::__type_26_cachetokens::CacheTokens;

#[derive(Deserialize)]
struct RawCacheTokens {
    #[serde(default)]
    read_tokens: Option<u64>,
    #[serde(default)]
    write_tokens: Option<u64>,
}

#[path = "report_types/__type_27_runmetrics.rs"]
mod __type_27_runmetrics;
pub use self::__type_27_runmetrics::RunMetrics;

#[derive(Deserialize)]
struct DeclaredRunMetrics {
    #[serde(default)]
    duration_ms: Option<u64>,
    #[serde(default)]
    exit_code: Option<i32>,
    #[serde(default)]
    total_tokens: Option<u64>,
    #[serde(default)]
    input_tokens: Option<u64>,
    #[serde(default)]
    output_tokens: Option<u64>,
    #[serde(default)]
    cached_tokens: Option<CacheTokens>,
    #[serde(default)]
    cost: Option<RunCost>,
    /// Written by every release before a run's cost said which harness could not price
    /// it. Read as a priced run, because only a harness that prices its runs ever wrote
    /// a number here.
    #[serde(default)]
    cost_usd: Option<f64>,
    #[serde(default)]
    transcript: Option<TranscriptMetrics>,
}

/// The shape a run's metrics are written in, which is the shape every earlier release
/// still reads. `cost_usd` was that release's whole vocabulary for cost, so a run that
/// carries a price keeps publishing one; a run nobody priced has no number to put there,
/// which is what its absence has always meant.
#[derive(Serialize, JsonSchema)]
#[schemars(rename = "RunMetrics")]
struct SerializedRunMetrics<'a> {
    duration_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    exit_code: Option<i32>,
    /// The tokens every harness agrees to count the same way: input plus output, never a
    /// cached count folded in. See `cached_tokens` for what each harness billed again.
    total_tokens: Option<u64>,
    input_tokens: Option<u64>,
    output_tokens: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cached_tokens: Option<CacheTokens>,
    /// What this run cost, or why nobody can say.
    ///
    /// A bare number here could not tell a harness that prices nothing from a harness
    /// that priced everything but this run, so a reader totalling a mixed history counted
    /// the first as a run that cost nothing.
    cost: Option<&'a RunCost>,
    /// The price alone, for readers written before `cost` could say why a run carries
    /// none. Absent for exactly the runs that carry no price.
    cost_usd: Option<f64>,
    /// Turn and per-tool counts read off the run's transcript; absent for a run that
    /// left no transcript, and for every run recorded before these were measured.
    #[serde(skip_serializing_if = "Option::is_none")]
    transcript: Option<&'a TranscriptMetrics>,
}

impl<'a> From<&'a RunMetrics> for SerializedRunMetrics<'a> {
    fn from(metrics: &'a RunMetrics) -> Self {
        Self {
            duration_ms: metrics.duration_ms,
            exit_code: metrics.exit_code,
            total_tokens: metrics.total_tokens,
            input_tokens: metrics.input_tokens,
            output_tokens: metrics.output_tokens,
            cached_tokens: metrics.cached_tokens,
            cost: metrics.cost.as_ref(),
            cost_usd: metrics.cost.as_ref().and_then(RunCost::usd),
            transcript: metrics.transcript.as_ref(),
        }
    }
}

#[path = "report_types/__type_28_summariessection.rs"]
mod __type_28_summariessection;
pub use self::__type_28_summariessection::SummariesSection;

#[path = "report_types/__type_29_scenariosummary.rs"]
mod __type_29_scenariosummary;
pub use self::__type_29_scenariosummary::ScenarioSummary;

pub fn build_report_bundle(
    fs: &impl FileSystem,
    skill_path: &Path,
    user_skill_path: &Path,
    skill_name: &str,
    model_config_label: &str,
    scenarios: &[ScenarioKind],
    options: BuildReportOptions,
) -> Result<ReportBundle> {
    if scenarios.is_empty() {
        return Err(EvalError::Validation(
            ValidationError::for_field("scenarios", "at least one scenario is required").into(),
        ));
    }

    let mut seen = HashSet::new();
    for scenario in scenarios {
        if !seen.insert(*scenario) {
            return Err(EvalError::Validation(
                ValidationError::for_field("scenarios", format!("duplicate scenario '{}'", scenario.as_str())).into(),
            ));
        }
    }

    let skill_md_path = skill_path.join("SKILL.md");
    let skill_md = fs.read_to_string(&skill_md_path)?;
    let skill_hash = sha256_digest(&skill_md);

    let (old_skill_path_str, old_skill_hash) = match &options.old_skill_path {
        Some(old_path) => {
            let old_skill_md = fs.read_to_string(&old_path.join("SKILL.md"))?;
            let old_hash = sha256_digest(&old_skill_md);
            let user_path = options
                .user_old_skill_path
                .as_ref()
                .map(|path| path_to_string(path))
                .unwrap_or_else(|| path_to_string(old_path));
            (Some(user_path), Some(old_hash))
        }
        None => (None, None),
    };

    let compiled_suite = resolve_eval_suite(fs, skill_path, &options.eval_dir)?;
    let evals_hash = compiled_suite.hash;
    let mut suite: EvalSuite = compiled_suite.suite;
    let declared_cases: Vec<DeclaredEvalCase> = suite
        .evals
        .iter()
        .map(|case| DeclaredEvalCase {
            id: case.id.to_string(),
            split: Some(case.split),
        })
        .collect();
    suite.evals = options.cases.apply(suite.evals)?;
    let case_selection = options.cases.record(suite.evals.len(), declared_cases);
    let eval_slugs = slugs_for_suite(&suite);
    let iteration = options.iteration.unwrap_or(1);
    let attempts = options.attempts;

    let user_skill_path_str = path_to_string(user_skill_path);
    let eval_dir_str = options.eval_dir.as_str();
    let evals_path_str = match compiled_suite.source {
        EvalSource::Manifest { .. } => format!("{user_skill_path_str}/{eval_dir_str}/evals.json"),
        EvalSource::CaseDirectories { .. } => format!("{user_skill_path_str}/{eval_dir_str}"),
    };

    let dimensions = build_dimensions(
        &suite,
        &skill_hash,
        old_skill_hash.as_deref(),
        model_config_label,
        scenarios,
        &eval_slugs,
    );
    let (runs, workspace_dirs) = build_runs(
        &suite,
        scenarios,
        model_config_label,
        iteration,
        attempts,
        &eval_slugs,
        options.skill_staging,
    );
    let summaries = build_summaries(scenarios, &suite, attempts);

    let report_id = options.report_id.unwrap_or_else(generate_report_id);
    let generated_at = options
        .generated_at
        .unwrap_or_else(|| Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true));

    let document = ReportDocument {
        report: ReportSection {
            id: report_id.clone(),
            generated_at,
            iteration,
            producer: ProducerSection {
                name: "trg".to_string(),
                version: env!("CARGO_PKG_VERSION").to_string(),
            },
            runner: options.runner.clone(),
            runner_binary: options.runner_binary.clone(),
            runner_version: options.runner_version.clone(),
            environment: options.environment,
            permission: options.permission,
            allowed_tools: options.allowed_tools.clone(),
            telemetry_forwarding: options.telemetry_forwarding,
            ci: build_ci_section(),
            trace: None,
        },
        suite: SuiteSection {
            skill_name: skill_name.to_string(),
            skill_path: user_skill_path_str,
            skill_hash: skill_hash.clone(),
            evals_path: evals_path_str,
            evals_hash,
            eval_dir: options.eval_dir.clone(),
            old_skill_path: old_skill_path_str,
            old_skill_hash,
            case_selection,
        },
        dimensions,
        runs,
        assertion_results: Vec::new(),
        summaries: SummariesSection {
            by_scenario: summaries.by_scenario,
            human_feedback: None,
        },
        improvement_feedback: Vec::new(),
        comparisons: Vec::new(),
        iteration_summary: None,
        budget: None,
    };

    Ok(ReportBundle {
        report_id,
        skill_name: skill_name.to_string(),
        document,
        workspace_dirs,
    })
}

#[path = "report_types/__type_30_writereportoptions.rs"]
mod __type_30_writereportoptions;
pub use self::__type_30_writereportoptions::WriteReportOptions;

pub fn write_report_bundle(out_root: &Path, bundle: &ReportBundle, options: WriteReportOptions) -> Result<PathBuf> {
    let report_dir = out_root.join(&bundle.skill_name).join(&bundle.report_id);

    ensure_iteration_available(
        out_root,
        &bundle.skill_name,
        options.iteration,
        options.force,
        Some(&report_dir),
    )?;

    if report_dir.try_exists()? {
        if options.force {
            std::fs::remove_dir_all(&report_dir)?;
        } else {
            return Err(EvalError::Io(std::io::Error::new(
                std::io::ErrorKind::AlreadyExists,
                format!(
                    "report directory already exists: {} (pass --force to overwrite)",
                    report_dir.display()
                ),
            )));
        }
    }

    std::fs::create_dir_all(&report_dir)?;

    for relative_workspace_dir in &bundle.workspace_dirs {
        std::fs::create_dir_all(report_dir.join(relative_workspace_dir))?;
        std::fs::create_dir_all(report_dir.join(relative_workspace_dir).join(OUTPUTS_DIR))?;
    }

    let eval_slugs: std::collections::HashMap<_, _> = bundle
        .document
        .dimensions
        .eval_cases
        .iter()
        .map(|eval_case| (eval_case.id.clone(), eval_case.slug.clone()))
        .collect();
    write_docs_mirror_layout(&report_dir, bundle, options.iteration, &eval_slugs)?;

    let report_json = serde_json::to_string_pretty(&bundle.document)?;
    std::fs::write(report_dir.join("report.json"), report_json)?;

    Ok(report_dir)
}

pub fn sync_human_feedback(report_dir: &Path) -> Result<()> {
    let report_path = report_dir.join("report.json");
    let content = std::fs::read_to_string(&report_path)?;
    let mut document: ReportDocument = serde_json::from_str(&content)?;

    let entries = load_run_feedback_entries(report_dir)?;
    let total_runs = document.runs.len();
    document.summaries.human_feedback = if entries.is_empty() {
        None
    } else {
        Some(summarize_feedback(total_runs, &entries))
    };
    document.improvement_feedback = collect_improvement_feedback(&entries);

    for run in document.runs.iter_mut() {
        run.artifacts.retain(|artifact| {
            artifact
                .get("kind")
                .and_then(|value| value.as_str())
                .is_none_or(|kind| kind != "human_feedback")
        });

        let feedback_path = feedback_path_for_run(report_dir, &run.paths.workspace);
        if !feedback_path.is_file() {
            continue;
        }

        let relative = feedback_path
            .strip_prefix(report_dir)
            .map(|path| path.to_string_lossy().into_owned())
            .unwrap_or_else(|_| feedback_path.display().to_string());

        run.artifacts.push(artifact("human_feedback", relative));
    }

    let report_json = serde_json::to_string_pretty(&document)?;
    std::fs::write(report_path, report_json)?;
    Ok(())
}

pub fn read_feedback_for_run(report_dir: &Path, workspace_rel: &str) -> Result<Option<FeedbackDocument>> {
    let feedback_path = feedback_path_for_run(report_dir, workspace_rel);
    if !feedback_path.is_file() {
        return Ok(None);
    }

    let content = std::fs::read_to_string(&feedback_path)?;
    Ok(Some(super::feedback::parse_feedback_document(&content)?))
}

fn build_dimensions(
    suite: &EvalSuite,
    skill_hash: &str,
    old_skill_hash: Option<&str>,
    model_config_label: &str,
    scenarios: &[ScenarioKind],
    eval_slugs: &std::collections::HashMap<String, String>,
) -> DimensionsSection {
    let mut assertions = Vec::new();
    let mut eval_cases = Vec::with_capacity(suite.evals.len());

    for eval_case in &suite.evals {
        let mut assertion_ids = Vec::with_capacity(eval_case.graders.len());
        for (index, grader) in eval_case.graders.iter().enumerate() {
            let assertion_id = format!("{}:g{index}", eval_case.id);
            assertion_ids.push(assertion_id.clone());
            assertions.push(AssertionDimension {
                id: assertion_id,
                eval_case_id: eval_case.id.to_string(),
                text: grader.grader.describe(),
                name: grader.name.as_ref().map(ToString::to_string),
            });
        }

        eval_cases.push(EvalCaseDimension {
            id: eval_case.id.to_string(),
            slug: eval_slugs
                .get(eval_case.id.as_str())
                .cloned()
                .unwrap_or_else(|| super::layout::eval_slug(eval_case.id.as_str())),
            name: eval_case.name.as_ref().map(|name| name.as_str().to_string()),
            description: eval_case
                .description
                .as_ref()
                .map(|description| description.as_str().to_string()),
            priority: eval_case.priority,
            prompt: eval_case.prompt.as_str().to_string(),
            expected_output: eval_case.expected_output.as_str().to_string(),
            files: eval_case.files.iter().map(|file| file.as_str().to_string()).collect(),
            assertion_ids,
        });
    }

    let mut skill_revisions = vec![SkillRevisionDimension {
        id: "current".to_string(),
        skill_hash: skill_hash.to_string(),
    }];
    if let Some(old_hash) = old_skill_hash {
        skill_revisions.push(SkillRevisionDimension {
            id: "old".to_string(),
            skill_hash: old_hash.to_string(),
        });
    }

    DimensionsSection {
        eval_cases,
        assertions,
        skill_revisions,
        model_configs: vec![ModelConfigDimension {
            id: model_config_label.to_string(),
            // No run has executed yet at scaffold time, so nothing is known to be
            // captured. `recompute_model_capture_status` corrects this once runs exist.
            capture_status: ModelCaptureStatus::Incomplete,
            label: model_config_label.to_string(),
            parameters: serde_json::Map::new(),
            parameter_sources: serde_json::Map::new(),
            extra: serde_json::Map::new(),
        }],
        scenarios: scenarios
            .iter()
            .map(|scenario| ScenarioDimension {
                id: *scenario,
                kind: *scenario,
            })
            .collect(),
        grading_strategies: Vec::new(),
    }
}

/// Recomputes each model config's capture status from the runs actually recorded against
/// it, once execution has given `runner_model` a real value to check.
///
/// `build_dimensions` runs before any run executes and cannot know whether every run's
/// model will resolve, so it always scaffolds `Incomplete`; this is the pass that can
/// actually tell, and is meant to run again after every re-execution of a bundle's runs.
pub fn recompute_model_capture_status(document: &mut ReportDocument) {
    let ReportDocument { runs, dimensions, .. } = document;
    for config in dimensions.model_configs.iter_mut() {
        let mut saw_any = false;
        let complete = runs
            .iter()
            .filter(|run| run.model_config_id == config.id)
            .inspect(|_| saw_any = true)
            .all(|run| run.runner_model.is_some());
        config.capture_status = if saw_any && complete {
            ModelCaptureStatus::Complete
        } else {
            ModelCaptureStatus::Incomplete
        };
    }
}

/// Recomputes each scenario's run counts and `pass_at_k`/`pass_pow_k` rates from the
/// document's own runs.
///
/// `case_score` is set by grading, which runs after a bundle's runs are first written,
/// so this is meant to run again both right after execution and again after grading:
/// a summary built only once, before grading, would keep reporting zero graded trials
/// for the lifetime of the report.
pub fn recompute_scenario_summaries(document: &mut ReportDocument) {
    let mut counts: HashMap<ScenarioKind, (usize, usize, usize, usize)> = HashMap::new();
    let mut case_attempts: HashMap<ScenarioKind, HashMap<&str, Vec<bool>>> = HashMap::new();
    for run in &document.runs {
        let entry = counts.entry(run.scenario_id).or_insert((0, 0, 0, 0));
        entry.0 += 1;
        match run.status.as_str() {
            "completed" => entry.1 += 1,
            "skipped" => entry.2 += 1,
            "failed" | "timeout" | "budget_exhausted" => entry.3 += 1,
            _ => {}
        }
        if let Some(passed) = run.k_attempt_outcome() {
            case_attempts
                .entry(run.scenario_id)
                .or_default()
                .entry(run.eval_case_id.as_str())
                .or_default()
                .push(passed);
        }
    }
    for summary in document.summaries.by_scenario.iter_mut() {
        if let Some((total, passed, skipped, failed)) = counts.get(&summary.scenario_id) {
            summary.total_runs = *total;
            summary.passed_runs = *passed;
            summary.skipped_runs = *skipped;
            summary.failed_runs = *failed;
        }

        let k_counts = super::proportion::k_case_counts(
            case_attempts
                .get(&summary.scenario_id)
                .into_iter()
                .flat_map(|cases| cases.values())
                .filter_map(|attempts| super::proportion::case_k_outcome(attempts.iter().copied())),
        );
        summary.pass_at_k = ScoredRate::from_counts(k_counts.any_pass, k_counts.trials);
        summary.pass_pow_k = ScoredRate::from_counts(k_counts.all_pass, k_counts.trials);
    }
}

fn build_runs(
    suite: &EvalSuite,
    scenarios: &[ScenarioKind],
    model_config_label: &str,
    iteration: u32,
    attempts: Option<AttemptCount>,
    eval_slugs: &std::collections::HashMap<String, String>,
    _skill_staging: SkillStaging,
) -> (Vec<RunRecord>, Vec<String>) {
    let mut runs = Vec::new();
    let mut workspace_dirs = Vec::new();
    let mut run_number = 1usize;

    for eval_case in &suite.evals {
        let eval_slug = eval_slugs
            .get(eval_case.id.as_str())
            .cloned()
            .unwrap_or_else(|| super::layout::eval_slug(eval_case.id.as_str()));

        let draws = effective_attempts(eval_case, attempts);

        for scenario in scenarios {
            for attempt in draws.draws() {
                let run_id = format!("run-{run_number:03}");
                let workspace_path = format!("runs/{run_id}/workspace");
                let outputs_path = format!("{workspace_path}/{OUTPUTS_DIR}");
                let mirror_path = super::layout::scenario_mirror_path(
                    iteration,
                    &eval_slug,
                    scenario.as_str(),
                    attempt,
                    draws.count(),
                );
                workspace_dirs.push(workspace_path.clone());
                runs.push(RunRecord {
                    id: run_id,
                    eval_case_id: eval_case.id.to_string(),
                    eval_slug: eval_slug.clone(),
                    split: eval_case.split,
                    scenario_id: *scenario,
                    iteration,
                    model_config_id: model_config_label.to_string(),
                    runner_model: None,
                    runner_model_source: None,
                    skill_revision_id: match scenario {
                        ScenarioKind::OldSkill => "old".to_string(),
                        _ => "current".to_string(),
                    },
                    attempt,
                    status: "skipped".to_string(),
                    runner_invocations: 1,
                    failure_kind: None,
                    paths: RunPaths {
                        workspace: workspace_path,
                        outputs: outputs_path,
                    },
                    mirror_path,
                    tool_grant: None,
                    artifacts: Vec::new(),
                    metrics: RunMetrics::default(),
                    cache: None,
                    skill_integrity: None,
                    read_only_fixture_violations: Vec::new(),
                    warnings: Vec::new(),
                    mock_violations: Vec::new(),
                    case_score: None,
                    trace: None,
                    grade_trace: None,
                });
                run_number += 1;
            }
        }
    }

    (runs, workspace_dirs)
}

/// Counts the draws each case actually takes rather than multiplying one count by the case
/// count, because a case can pin its own: a uniform multiplication would have the summary
/// claim a run total the report does not contain.
fn build_summaries(scenarios: &[ScenarioKind], suite: &EvalSuite, attempts: Option<AttemptCount>) -> SummariesSection {
    let total_per_scenario: usize = suite
        .evals
        .iter()
        .map(|case| effective_attempts(case, attempts).count() as usize)
        .sum();
    SummariesSection {
        by_scenario: scenarios
            .iter()
            .map(|scenario| ScenarioSummary {
                scenario_id: *scenario,
                total_runs: total_per_scenario,
                passed_runs: 0,
                skipped_runs: total_per_scenario,
                failed_runs: 0,
                pass_at_k: ScoredRate::default(),
                pass_pow_k: ScoredRate::default(),
            })
            .collect(),
        human_feedback: None,
    }
}

fn build_ci_section() -> Option<CiSection> {
    if std::env::var("GITHUB_ACTIONS").ok().as_deref() != Some("true") {
        return None;
    }

    Some(CiSection {
        provider: "github-actions".to_string(),
        run_id: env_var("GITHUB_RUN_ID"),
        run_attempt: env_var("GITHUB_RUN_ATTEMPT"),
        workflow: env_var("GITHUB_WORKFLOW"),
        job: env_var("GITHUB_JOB"),
        commit: env_var("GITHUB_SHA"),
        git_ref: env_var("GITHUB_REF"),
    })
}

fn env_var(key: &str) -> Option<String> {
    std::env::var(key).ok().filter(|value| !value.is_empty())
}

fn sha256_digest(content: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(content.as_bytes());
    format!("sha256:{}", super::hex_encode(hasher.finalize()))
}

fn path_to_string(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn generate_report_id() -> String {
    let timestamp = Utc::now().format("%Y%m%dT%H%M%SZ");
    format!("{timestamp}-{}", random_hex_8())
}

fn random_hex_8() -> String {
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let mixed = (seed as u64) ^ ((seed >> 64) as u64) ^ (std::process::id() as u64);
    format!("{:08x}", mixed as u32)
}

#[cfg(test)]
mod tests;

#[derive(Serialize)]
struct ArtifactDocument<'a> {
    kind: &'a str,
    path: String,
}

pub(crate) fn artifact(kind: &str, path: String) -> serde_json::Value {
    serde_json::to_value(ArtifactDocument { kind, path }).expect("artifact contains only strings")
}
