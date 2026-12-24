//! Whether a stronger model or configuration actually scores higher on the same suite.
//!
//! The operator lists report bundles weakest to strongest; this never ranks models
//! itself. Each adjacent pair's `with_skill` assertion pass rate is compared with a
//! Newcombe interval the same way a keep-or-revert verdict compares iterations, so a
//! configuration that reads as stronger only because of noise is not read as a real gain,
//! and a case where the stronger configuration scored lower is surfaced as an outlier: the
//! article treats that as a sign of an ambiguous case or a miscalibrated grader.

mod constants;
pub use constants::SCALING_FILE_NAME;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use chrono::{SecondsFormat, Utc};
use schemars::JsonSchema;
use serde::Serialize;
use thiserror::Error;

use super::benchmark::{aggregate_scenarios_for_records, FailedRunsMode, PassFailSummary};
use super::evals::EvalSplit;
use super::proportion::{self, Interval, Proportion};
use super::report::{ModelConfigDimension, ReportDocument, ScenarioKind};

#[derive(Error, Debug)]
pub enum ScalingError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("model scaling compares at least two report bundles weakest to strongest, got {0}")]
    NotEnoughBundles(usize),

    #[error(
        "'{bundle}' was built from suite {actual}, but '{first}' was built from suite {expected}: model scaling only compares configurations run against the same suite"
    )]
    SuiteHashMismatch {
        first: String,
        bundle: String,
        expected: String,
        actual: String,
    },

    /// A `report_dir` argument's `report.json` could not be read or parsed as the current
    /// schema. Named separately from [`Self::Io`] and [`Self::Json`], which `?` still reaches
    /// for elsewhere in this module: those never name which bundle failed, and a comparison
    /// takes several, so the raw IO or parse error alone leaves the operator checking every
    /// one of them.
    #[error("bundle '{report_dir}' could not be read as a report: {reason}")]
    UnreadableBundle { report_dir: PathBuf, reason: String },
}

pub type Result<T> = std::result::Result<T, ScalingError>;

/// A report bundle read from disk, kept alongside its directory since aggregating its
/// runs requires reading `grading.json`/`timing.json` back off that same directory.
struct LoadedBundle {
    report_dir: PathBuf,
    document: ReportDocument,
}

fn load_bundle(report_dir: &Path) -> Result<LoadedBundle> {
    let unreadable = |reason: String| ScalingError::UnreadableBundle {
        report_dir: report_dir.to_path_buf(),
        reason,
    };
    let content = std::fs::read_to_string(report_dir.join("report.json")).map_err(|e| unreadable(e.to_string()))?;
    let document: ReportDocument = serde_json::from_str(&content).map_err(|e| unreadable(e.to_string()))?;
    Ok(LoadedBundle {
        report_dir: report_dir.to_path_buf(),
        document,
    })
}

#[path = "scaling_types/__type_1_scalingverdict.rs"]
mod __type_1_scalingverdict;
pub use self::__type_1_scalingverdict::ScalingVerdict;

#[path = "scaling_types/__type_2_scalingdelta.rs"]
mod __type_2_scalingdelta;
pub use self::__type_2_scalingdelta::ScalingDelta;

#[path = "scaling_types/__type_3_scalingcomparison.rs"]
mod __type_3_scalingcomparison;
pub use self::__type_3_scalingcomparison::ScalingComparison;

#[path = "scaling_types/__type_4_scalingoutlier.rs"]
mod __type_4_scalingoutlier;
pub use self::__type_4_scalingoutlier::ScalingOutlier;

#[path = "scaling_types/__type_5_scalingbundlesummary.rs"]
mod __type_5_scalingbundlesummary;
pub use self::__type_5_scalingbundlesummary::ScalingBundleSummary;

#[path = "scaling_types/__type_6_scalingstep.rs"]
mod __type_6_scalingstep;
pub use self::__type_6_scalingstep::ScalingStep;

#[path = "scaling_types/__type_7_scalingdocument.rs"]
mod __type_7_scalingdocument;
pub use self::__type_7_scalingdocument::ScalingDocument;

pub fn build_scaling_document(report_dirs: &[PathBuf], failed_runs: FailedRunsMode) -> Result<ScalingDocument> {
    if report_dirs.len() < 2 {
        return Err(ScalingError::NotEnoughBundles(report_dirs.len()));
    }

    let loaded: Vec<LoadedBundle> = report_dirs
        .iter()
        .map(|report_dir| load_bundle(report_dir))
        .collect::<Result<_>>()?;

    let first_dir = loaded[0].report_dir.display().to_string();
    let expected_hash = loaded[0].document.suite.evals_hash.clone();
    for bundle in &loaded[1..] {
        let actual_hash = &bundle.document.suite.evals_hash;
        if *actual_hash != expected_hash {
            return Err(ScalingError::SuiteHashMismatch {
                first: first_dir,
                bundle: bundle.report_dir.display().to_string(),
                expected: expected_hash,
                actual: actual_hash.clone(),
            });
        }
    }

    let bundles: Vec<ScalingBundleSummary> = loaded.iter().map(summarize_bundle).collect();
    let steps: Vec<ScalingStep> = loaded
        .windows(2)
        .map(|pair| build_step(&pair[0], &pair[1], failed_runs))
        .collect();
    let end_to_end = build_step(&loaded[0], &loaded[loaded.len() - 1], failed_runs);

    Ok(ScalingDocument {
        generated_at: Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true),
        suite_evals_hash: expected_hash,
        bundles,
        steps,
        end_to_end,
    })
}

pub fn write_scaling(report_dir: &Path, document: &ScalingDocument) -> Result<PathBuf> {
    let output_path = report_dir.join(SCALING_FILE_NAME);
    let json = serde_json::to_string_pretty(document)?;
    std::fs::write(&output_path, &json)?;
    Ok(output_path)
}

/// Whether any step, overall or on any split, or the end-to-end comparison, regressed.
pub fn any_regression(document: &ScalingDocument) -> bool {
    document.steps.iter().any(step_regressed) || step_regressed(&document.end_to_end)
}

fn step_regressed(step: &ScalingStep) -> bool {
    matches!(step.comparison.overall, ScalingVerdict::Regressed(_))
        || step
            .comparison
            .by_split
            .values()
            .any(|verdict| matches!(verdict, ScalingVerdict::Regressed(_)))
}

fn summarize_bundle(bundle: &LoadedBundle) -> ScalingBundleSummary {
    ScalingBundleSummary {
        report_dir: bundle.report_dir.display().to_string(),
        report_id: bundle.document.report.id.clone(),
        model_config: bundle.document.dimensions.model_configs.first().cloned(),
    }
}

fn build_step(weaker: &LoadedBundle, stronger: &LoadedBundle, failed_runs: FailedRunsMode) -> ScalingStep {
    let overall = compare_with_skill(weaker, stronger, None, failed_runs);
    let by_split: BTreeMap<EvalSplit, ScalingVerdict> = EvalSplit::ALL
        .into_iter()
        .map(|split| (split, compare_with_skill(weaker, stronger, Some(split), failed_runs)))
        .collect();

    ScalingStep {
        weaker: summarize_bundle(weaker),
        stronger: summarize_bundle(stronger),
        comparison: ScalingComparison { overall, by_split },
        outliers: find_outliers(weaker, stronger, failed_runs),
    }
}

fn compare_with_skill(
    weaker: &LoadedBundle,
    stronger: &LoadedBundle,
    split: Option<EvalSplit>,
    failed_runs: FailedRunsMode,
) -> ScalingVerdict {
    let weaker_summary = with_skill_assertions(weaker, split, failed_runs);
    let stronger_summary = with_skill_assertions(stronger, split, failed_runs);

    let (Some(weaker_proportion), Some(stronger_proportion)) = (
        Proportion::observed(weaker_summary.passed, weaker_summary.failed),
        Proportion::observed(stronger_summary.passed, stronger_summary.failed),
    ) else {
        return ScalingVerdict::NoRuns;
    };

    let interval = proportion::difference(stronger_proportion, weaker_proportion);
    let delta = ScalingDelta {
        weaker_pass_rate: weaker_proportion.rate(),
        stronger_pass_rate: stronger_proportion.rate(),
        pass_rate_delta: stronger_proportion.rate() - weaker_proportion.rate(),
        pass_rate_delta_interval: interval,
    };

    if interval.low() > 0.0 {
        ScalingVerdict::Improved(delta)
    } else if interval.high() < 0.0 {
        ScalingVerdict::Regressed(delta)
    } else {
        ScalingVerdict::Flat(delta)
    }
}

fn with_skill_assertions(
    bundle: &LoadedBundle,
    split: Option<EvalSplit>,
    failed_runs: FailedRunsMode,
) -> PassFailSummary {
    let runs = bundle.document.runs.iter().filter(|run| {
        run.scenario_id == ScenarioKind::WithSkill && split.map(|wanted| run.split == wanted).unwrap_or(true)
    });
    let (scenarios, _deltas) = aggregate_scenarios_for_records(&bundle.report_dir, runs, failed_runs);
    scenarios
        .get(ScenarioKind::WithSkill.as_str())
        .map(|benchmark| benchmark.completed.assertions.clone())
        .unwrap_or_default()
}

fn find_outliers(weaker: &LoadedBundle, stronger: &LoadedBundle, failed_runs: FailedRunsMode) -> Vec<ScalingOutlier> {
    let mut case_ids: BTreeSet<&str> = BTreeSet::new();
    case_ids.extend(weaker.document.runs.iter().map(|run| run.eval_case_id.as_str()));
    case_ids.extend(stronger.document.runs.iter().map(|run| run.eval_case_id.as_str()));

    case_ids
        .into_iter()
        .filter_map(|eval_case_id| {
            let weaker_rate = case_with_skill_pass_rate(weaker, eval_case_id, failed_runs)?;
            let stronger_rate = case_with_skill_pass_rate(stronger, eval_case_id, failed_runs)?;
            (stronger_rate < weaker_rate).then_some(ScalingOutlier {
                eval_case_id: eval_case_id.to_string(),
                weaker_pass_rate: weaker_rate,
                stronger_pass_rate: stronger_rate,
            })
        })
        .collect()
}

fn case_with_skill_pass_rate(bundle: &LoadedBundle, eval_case_id: &str, failed_runs: FailedRunsMode) -> Option<f64> {
    let runs = bundle
        .document
        .runs
        .iter()
        .filter(|run| run.scenario_id == ScenarioKind::WithSkill && run.eval_case_id == eval_case_id);
    let (scenarios, _deltas) = aggregate_scenarios_for_records(&bundle.report_dir, runs, failed_runs);
    let assertions = &scenarios.get(ScenarioKind::WithSkill.as_str())?.completed.assertions;
    (assertions.total > 0).then_some(assertions.pass_rate)
}

#[cfg(test)]
#[path = "scaling_tests.rs"]
mod tests;
