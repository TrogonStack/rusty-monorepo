use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use chrono::{SecondsFormat, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::arm_timing::{ArmTiming, TimingFileInput};
use super::budget::RunCost;
use super::dispersion::{self, AssertionKey, FlakinessLedger, FlakyAssertionRecord, MetricSample};
use super::eval_suite_drift::{
    detect_eval_suite_drift_snapshots, load_report_drift_snapshot, maybe_emit_eval_suite_drift_warning,
    parse_report_iteration, EvalSuiteDriftWarning,
};
use super::evals::{EvalError, EvalSplit, Result};
use super::grading::telemetry::{phase, phase_span};
use super::headroom::{evaluate_headroom, HeadroomThreshold, HeadroomWarning};
use super::iteration_summary::detect_previous_report_dir;
use super::proportion::{self, Interval, Proportion};
use super::report::{RunRecord, ScenarioKind};
use super::shift::Shift;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, clap::ValueEnum, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FailedRunsMode {
    #[default]
    Bucket,
    Exclude,
    Zero,
}

#[path = "benchmark_types/__type_1_benchmarkoptions.rs"]
mod __type_1_benchmarkoptions;
pub use self::__type_1_benchmarkoptions::BenchmarkOptions;

#[path = "benchmark_types/__type_2_benchmarkdocument.rs"]
mod __type_2_benchmarkdocument;
pub use self::__type_2_benchmarkdocument::BenchmarkDocument;

#[path = "benchmark_types/__type_3_evalscenarioattemptrow.rs"]
mod __type_3_evalscenarioattemptrow;
pub use self::__type_3_evalscenarioattemptrow::EvalScenarioAttemptRow;

#[path = "benchmark_types/__type_4_attemptpassratestats.rs"]
mod __type_4_attemptpassratestats;
pub use self::__type_4_attemptpassratestats::AttemptPassRateStats;

#[path = "benchmark_types/__type_5_iterationsummary.rs"]
mod __type_5_iterationsummary;
pub use self::__type_5_iterationsummary::IterationSummary;

#[path = "benchmark_types/__type_6_metricoutlier.rs"]
mod __type_6_metricoutlier;
pub use self::__type_6_metricoutlier::MetricOutlier;

#[path = "benchmark_types/__type_7_scenariobenchmark.rs"]
mod __type_7_scenariobenchmark;
pub use self::__type_7_scenariobenchmark::ScenarioBenchmark;

#[path = "benchmark_types/__type_8_completedbucket.rs"]
mod __type_8_completedbucket;
pub use self::__type_8_completedbucket::CompletedBucket;

#[path = "benchmark_types/__type_9_runbucketsummary.rs"]
mod __type_9_runbucketsummary;
pub use self::__type_9_runbucketsummary::RunBucketSummary;

#[path = "benchmark_types/__type_10_skippedbucket.rs"]
mod __type_10_skippedbucket;
pub use self::__type_10_skippedbucket::SkippedBucket;

#[path = "benchmark_types/__type_11_passfailsummary.rs"]
mod __type_11_passfailsummary;
pub use self::__type_11_passfailsummary::PassFailSummary;

#[path = "benchmark_types/__type_12_durationstats.rs"]
mod __type_12_durationstats;
pub use self::__type_12_durationstats::DurationStats;

#[path = "benchmark_types/__type_13_tokenstats.rs"]
mod __type_13_tokenstats;
pub use self::__type_13_tokenstats::TokenStats;

/// The shape a bucket's tokens are written in, which is the shape every earlier release
/// still reads. `cost_usd` was that release's whole vocabulary for cost, and it was read
/// as the bucket's cost, so it is published for exactly the buckets whose total is that:
/// a partial total under that name is the reading this field was changed to stop.
#[derive(Serialize, JsonSchema)]
#[schemars(rename = "TokenStats")]
struct SerializedTokenStats<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    total: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    input: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    output: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cost: Option<&'a BucketCost>,
    /// The bucket's cost alone, for readers written before `cost` could say what a total
    /// covers. Published only for a bucket every run of which was priced.
    #[serde(skip_serializing_if = "Option::is_none")]
    cost_usd: Option<f64>,
}

impl<'a> From<&'a TokenStats> for SerializedTokenStats<'a> {
    fn from(stats: &'a TokenStats) -> Self {
        Self {
            total: stats.total,
            input: stats.input,
            output: stats.output,
            cost: stats.cost.as_ref(),
            cost_usd: stats.cost.as_ref().and_then(BucketCost::whole_bucket_usd),
        }
    }
}

#[path = "benchmark_types/__type_14_bucketcost.rs"]
mod __type_14_bucketcost;
pub use self::__type_14_bucketcost::BucketCost;

#[path = "benchmark_types/__type_15_scenariodeltas.rs"]
mod __type_15_scenariodeltas;
pub use self::__type_15_scenariodeltas::ScenarioDeltas;

#[path = "benchmark_types/__type_16_scenariodelta.rs"]
mod __type_16_scenariodelta;
pub use self::__type_16_scenariodelta::ScenarioDelta;

#[path = "benchmark_types/__type_17_armobservations.rs"]
mod __type_17_armobservations;
pub use self::__type_17_armobservations::ArmObservations;

#[path = "benchmark_types/__type_18_splitbenchmark.rs"]
mod __type_18_splitbenchmark;
pub use self::__type_18_splitbenchmark::SplitBenchmark;

#[path = "benchmark_types/__type_19_iterationcomparison.rs"]
mod __type_19_iterationcomparison;
pub use self::__type_19_iterationcomparison::IterationComparison;

#[derive(Debug, Clone, Deserialize)]
struct ReportForBenchmark {
    report: ReportMeta,
    runs: Vec<RunForBenchmark>,
}

#[derive(Debug, Clone, Deserialize)]
struct ReportMeta {
    id: String,
    #[serde(default, deserialize_with = "deserialize_iteration_meta")]
    iteration: Option<IterationMeta>,
}

fn deserialize_iteration_meta<'de, D>(deserializer: D) -> std::result::Result<Option<IterationMeta>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    if value.is_object() {
        IterationMeta::deserialize(value)
            .map(Some)
            .map_err(serde::de::Error::custom)
    } else {
        Ok(None)
    }
}

#[derive(Debug, Clone, Deserialize)]
struct IterationMeta {
    id: String,
    #[serde(default)]
    previous_id: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct RunForBenchmark {
    id: String,
    eval_case_id: String,
    #[serde(default)]
    split: EvalSplit,
    scenario_id: ScenarioKind,
    attempt: u32,
    status: String,
    paths: RunPathsForBenchmark,
    #[serde(default)]
    iteration_id: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct RunPathsForBenchmark {
    workspace: String,
}

impl From<&RunRecord> for RunForBenchmark {
    fn from(run: &RunRecord) -> Self {
        Self {
            id: run.id.clone(),
            eval_case_id: run.eval_case_id.clone(),
            split: run.split,
            scenario_id: run.scenario_id,
            attempt: run.attempt,
            status: run.status.clone(),
            paths: RunPathsForBenchmark {
                workspace: run.paths.workspace.clone(),
            },
            iteration_id: None,
        }
    }
}

/// Reduce runs already parsed as [`RunRecord`] the same way [`build_benchmark`] reduces its
/// own report parse, so a caller holding a [`super::report::ReportDocument`] never has to
/// duplicate the scenario, pass-rate, and delta math to summarize a subset of its runs.
pub(crate) fn aggregate_scenarios_for_records<'a>(
    report_dir: &Path,
    runs: impl Iterator<Item = &'a RunRecord>,
    mode: FailedRunsMode,
) -> (BTreeMap<String, ScenarioBenchmark>, ScenarioDeltas) {
    let converted: Vec<RunForBenchmark> = runs.map(RunForBenchmark::from).collect();
    aggregate_scenarios(report_dir, converted.iter(), mode)
}

#[derive(Debug, Clone, Deserialize, Default)]
struct GradingFileInput {
    #[serde(default)]
    assertion_results: Vec<AssertionResultInput>,
    #[serde(default)]
    summary: Option<GradingSummaryInput>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[allow(dead_code)]
struct AssertionResultInput {
    #[serde(default)]
    assertion: String,
    #[serde(default)]
    passed: bool,
    #[serde(default)]
    evidence: String,
    #[serde(default)]
    unsupported: Option<String>,
    #[serde(default)]
    excluded: Option<String>,
}

impl AssertionResultInput {
    fn is_scored(&self) -> bool {
        self.unsupported.is_none() && self.excluded.is_none()
    }
}

#[derive(Debug, Clone, Deserialize, Default)]
#[allow(dead_code)]
struct GradingSummaryInput {
    #[serde(default)]
    passed: usize,
    #[serde(default)]
    failed: usize,
    #[serde(default)]
    total: usize,
    #[serde(default)]
    pass_rate: f64,
}

#[derive(Debug, Clone, Default)]
struct RunSample {
    grading: Option<GradingFileInput>,
    timing: Option<TimingFileInput>,
    missing_grading: bool,
}

#[derive(Debug, Default)]
struct ScenarioAccumulator {
    completed: Vec<RunSample>,
    failed: Vec<RunSample>,
    skipped: usize,
}

pub fn build_benchmark(report_dir: &Path, options: BenchmarkOptions) -> Result<BenchmarkDocument> {
    let report = phase(phase_span!("read report"), || {
        let content = std::fs::read_to_string(report_dir.join("report.json"))?;
        Ok(serde_json::from_str::<ReportForBenchmark>(&content)?)
    })?;

    let aggregating = tracing::info_span!("aggregate scenarios").entered();
    let (scenario_map, deltas) = aggregate_scenarios(report_dir, report.runs.iter(), options.failed_runs);

    let by_split: BTreeMap<EvalSplit, SplitBenchmark> = EvalSplit::ALL
        .into_iter()
        .map(|split| {
            let (scenarios, deltas) = aggregate_scenarios(
                report_dir,
                report.runs.iter().filter(|run| run.split == split),
                options.failed_runs,
            );
            (
                split,
                SplitBenchmark {
                    scenarios,
                    deltas,
                    headroom: None,
                },
            )
        })
        .collect();

    let failed_runs = options.failed_runs;
    let allow_eval_suite_drift = options.allow_eval_suite_drift;
    let previous_report_dir = options.previous_report_dir.clone();
    let headroom_threshold = options.headroom_threshold;
    let iteration_comparison = build_iteration_comparison(report_dir, &report, failed_runs);
    let (by_eval_scenario, flaky_assertions) = build_by_eval_scenario(report_dir, &report.runs, failed_runs);
    let iteration_summary = build_iteration_summary(report_dir, &report.runs, flaky_assertions, failed_runs);
    drop(aggregating);
    let warnings = phase(phase_span!("check eval suite drift"), || {
        collect_eval_suite_drift_warnings(
            report_dir,
            BenchmarkOptions {
                failed_runs,
                allow_eval_suite_drift,
                previous_report_dir,
                headroom_threshold,
            },
        )
    })?;

    let case_splits: BTreeMap<String, EvalSplit> = report
        .runs
        .iter()
        .map(|run| (run.eval_case_id.clone(), run.split))
        .collect();
    let headroom_span = tracing::info_span!("build headroom").entered();
    let headroom = build_headroom(headroom_threshold, &scenario_map, &by_eval_scenario, &case_splits, None);
    let by_split: BTreeMap<EvalSplit, SplitBenchmark> = by_split
        .into_iter()
        .map(|(split, split_benchmark)| {
            let headroom = build_headroom(
                headroom_threshold,
                &split_benchmark.scenarios,
                &by_eval_scenario,
                &case_splits,
                Some(split),
            );
            (
                split,
                SplitBenchmark {
                    headroom,
                    ..split_benchmark
                },
            )
        })
        .collect();
    drop(headroom_span);

    Ok(BenchmarkDocument {
        report_id: report.report.id,
        generated_at: Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true),
        failed_runs_mode: failed_runs,
        scenarios: scenario_map,
        deltas,
        by_split,
        headroom,
        iteration_comparison,
        by_eval_scenario,
        iteration_summary,
        warnings,
    })
}

fn collect_eval_suite_drift_warnings(
    report_dir: &Path,
    options: BenchmarkOptions,
) -> Result<Vec<EvalSuiteDriftWarning>> {
    let current = load_report_drift_snapshot(report_dir)?;
    let previous = match options.previous_report_dir {
        Some(dir) => Some(load_report_drift_snapshot(&dir)?),
        None => detect_previous_report_dir(report_dir, current.iteration)
            .map(|previous| previous.drift_snapshot())
            .transpose()?,
    };

    let Some(previous) = previous else {
        return Ok(Vec::new());
    };

    let drift = detect_eval_suite_drift_snapshots(&current, &previous);
    maybe_emit_eval_suite_drift_warning(drift.as_ref(), options.allow_eval_suite_drift);

    Ok(drift
        .as_ref()
        .map(|report| vec![EvalSuiteDriftWarning::from(report)])
        .unwrap_or_default())
}

pub fn write_benchmark(report_dir: &Path, document: &BenchmarkDocument) -> Result<PathBuf> {
    phase(phase_span!("write benchmark"), || {
        write_benchmark_files(report_dir, document)
    })
}

fn write_benchmark_files(report_dir: &Path, document: &BenchmarkDocument) -> Result<PathBuf> {
    sync_iteration_summary_to_report(report_dir, &document.iteration_summary)?;

    let output_path = report_dir.join("benchmark.json");
    let json = serde_json::to_string_pretty(document)?;
    std::fs::write(&output_path, &json)?;

    if let Ok(iteration) = read_report_iteration(report_dir) {
        let iteration_benchmark = report_dir
            .join(super::layout::iteration_dir_name(iteration))
            .join("benchmark.json");
        if let Some(parent) = iteration_benchmark.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(iteration_benchmark, &json)?;
    }

    Ok(output_path)
}

fn read_report_iteration(report_dir: &Path) -> std::result::Result<u32, EvalError> {
    let content = std::fs::read_to_string(report_dir.join("report.json"))?;
    let value: serde_json::Value = serde_json::from_str(&content)?;
    parse_report_iteration(&value)
}

pub fn sync_iteration_summary_to_report(report_dir: &Path, summary: &IterationSummary) -> Result<()> {
    let report_path = report_dir.join("report.json");
    let content = std::fs::read_to_string(&report_path)?;
    let mut document: serde_json::Value = serde_json::from_str(&content)?;
    document["iteration_summary"] = serde_json::to_value(summary)?;
    std::fs::write(report_path, serde_json::to_string_pretty(&document)?)?;
    Ok(())
}

/// Group a set of runs by scenario and reduce each scenario to its stats and the deltas
/// between arms, the same reduction `build_benchmark` applies to the whole report and
/// `by_split` applies once per split, so a split's numbers are never a second, drifting
/// implementation of what the overall numbers already compute.
fn aggregate_scenarios<'a>(
    report_dir: &Path,
    runs: impl Iterator<Item = &'a RunForBenchmark>,
    mode: FailedRunsMode,
) -> (BTreeMap<String, ScenarioBenchmark>, ScenarioDeltas) {
    let scenarios = measure_scenarios(report_dir, runs, mode);
    let deltas = compute_scenario_deltas(&scenarios);
    let scenario_map: BTreeMap<String, ScenarioBenchmark> = scenarios
        .into_iter()
        .map(|(kind, measured)| (kind.as_str().to_string(), measured.benchmark))
        .collect();
    (scenario_map, deltas)
}

/// A scenario's published numbers beside the per-run timing they were summed from, which
/// only the deltas between arms read.
struct MeasuredScenario {
    benchmark: ScenarioBenchmark,
    completed_timing: ArmTiming,
}

fn measure_scenarios<'a>(
    report_dir: &Path,
    runs: impl Iterator<Item = &'a RunForBenchmark>,
    mode: FailedRunsMode,
) -> Vec<(ScenarioKind, MeasuredScenario)> {
    let mut by_scenario: HashMap<ScenarioKind, ScenarioAccumulator> = HashMap::new();
    for run in runs {
        let entry = by_scenario.entry(run.scenario_id).or_default();
        let sample = load_run_sample(report_dir, &run.paths.workspace);

        match classify_run(run, mode) {
            RunDisposition::Completed => entry.completed.push(sample),
            RunDisposition::Failed => entry.failed.push(sample),
            RunDisposition::Skipped => entry.skipped += 1,
            RunDisposition::Excluded => {}
        }
    }

    ScenarioKind::ALL
        .iter()
        .map(|scenario| {
            let accumulator = by_scenario.remove(scenario).unwrap_or_default();
            (*scenario, finalize_scenario(accumulator, mode))
        })
        .collect()
}

enum RunDisposition {
    Completed,
    Failed,
    Skipped,
    Excluded,
}

fn classify_run(run: &RunForBenchmark, mode: FailedRunsMode) -> RunDisposition {
    match run.status.as_str() {
        "skipped" => RunDisposition::Skipped,
        "failed" | "timeout" | "budget_exhausted" => match mode {
            FailedRunsMode::Exclude => RunDisposition::Excluded,
            FailedRunsMode::Zero | FailedRunsMode::Bucket => RunDisposition::Failed,
        },
        _ => RunDisposition::Completed,
    }
}

fn load_run_sample(report_dir: &Path, workspace_rel: &str) -> RunSample {
    let workspace_dir = report_dir.join(workspace_rel);
    let run_dir = workspace_dir
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| report_dir.to_path_buf());

    let grading_path = [run_dir.join("grading.json"), workspace_dir.join("grading.json")]
        .into_iter()
        .find(|path| path.is_file());
    let timing_path = [run_dir.join("timing.json"), workspace_dir.join("timing.json")]
        .into_iter()
        .find(|path| path.is_file());

    let grading = grading_path.as_ref().and_then(|path| read_json_file(path).ok());
    let timing = timing_path.as_ref().and_then(|path| read_json_file(path).ok());

    RunSample {
        missing_grading: grading.is_none(),
        grading,
        timing,
    }
}

fn read_json_file<T: for<'de> Deserialize<'de>>(path: &Path) -> std::result::Result<T, EvalError> {
    let content = std::fs::read_to_string(path)?;
    Ok(serde_json::from_str(&content)?)
}

fn finalize_scenario(accumulator: ScenarioAccumulator, mode: FailedRunsMode) -> MeasuredScenario {
    let zero_failed_count = if mode == FailedRunsMode::Zero {
        accumulator.failed.len()
    } else {
        0
    };

    let (completed, completed_timing) = summarize_completed(&accumulator.completed, zero_failed_count);
    MeasuredScenario {
        benchmark: ScenarioBenchmark {
            completed,
            failed: if mode == FailedRunsMode::Bucket && !accumulator.failed.is_empty() {
                Some(summarize_failed_bucket(&accumulator.failed))
            } else {
                None
            },
            skipped: SkippedBucket {
                run_count: accumulator.skipped,
            },
        },
        completed_timing,
    }
}

fn summarize_completed(samples: &[RunSample], zero_failed_count: usize) -> (CompletedBucket, ArmTiming) {
    let mut missing_grading = 0usize;
    let mut assertion_passed = 0usize;
    let mut assertion_failed = 0usize;
    let mut run_passed = 0usize;
    let mut run_failed = 0usize;
    let mut timing = ArmTiming::default();

    for sample in samples {
        timing.record_run(sample.timing.as_ref());
        if sample.missing_grading {
            missing_grading += 1;
        } else if let Some(grading) = &sample.grading {
            let summary = grading_summary(grading);
            assertion_passed += summary.passed;
            assertion_failed += summary.failed;

            if summary.failed == 0 && summary.total > 0 {
                run_passed += 1;
            } else if summary.total > 0 {
                run_failed += 1;
            }
        }
    }

    run_failed += zero_failed_count;
    timing.count_unread_runs(zero_failed_count);

    let bucket = CompletedBucket {
        run_count: timing.runs(),
        assertions: pass_fail_summary(assertion_passed, assertion_failed),
        runs: pass_fail_summary(run_passed, run_failed),
        duration_ms: timing.duration_stats(),
        tokens: timing.token_stats(),
        missing_grading,
        missing_timing: timing.missing_timing(),
    };
    (bucket, timing)
}

fn summarize_failed_bucket(samples: &[RunSample]) -> RunBucketSummary {
    let mut timing = ArmTiming::default();
    for sample in samples {
        timing.record_run(sample.timing.as_ref());
    }

    RunBucketSummary {
        run_count: timing.runs(),
        duration_ms: timing.duration_stats(),
        tokens: timing.token_stats(),
        missing_timing: timing.missing_timing(),
    }
}

fn grading_summary(grading: &GradingFileInput) -> PassFailSummary {
    if let Some(summary) = &grading.summary {
        if summary.total > 0 {
            return pass_fail_summary(summary.passed, summary.failed);
        }
    }

    let scored = grading.assertion_results.iter().filter(|result| result.is_scored());
    let passed = scored.clone().filter(|result| result.passed).count();
    let failed = scored.count().saturating_sub(passed);
    pass_fail_summary(passed, failed)
}

fn pass_fail_summary(passed: usize, failed: usize) -> PassFailSummary {
    let total = passed + failed;
    let pass_rate = if total == 0 { 0.0 } else { passed as f64 / total as f64 };
    PassFailSummary {
        passed,
        failed,
        total,
        pass_rate,
    }
}

pub fn duration_stats(values: &[u64]) -> DurationStats {
    if values.is_empty() {
        return DurationStats::default();
    }

    let mut sorted = values.to_vec();
    sorted.sort_unstable();
    let total: u64 = sorted.iter().sum();
    let mean = total as f64 / sorted.len() as f64;
    let mut stats = DurationStats {
        mean,
        p50: percentile(&sorted, 0.50),
        p95: percentile(&sorted, 0.95),
        total,
        stddev: None,
        median: None,
        mad: None,
    };
    if sorted.len() >= 3 {
        stats.stddev = Some(stddev(&sorted, mean));
    }
    if dispersion::SampleFloor::dispersion().admits(values.len()) {
        if let Some(measured) = dispersion::Dispersion::measure(values) {
            stats.median = Some(measured.centre());
            stats.mad = Some(measured.spread());
        }
    }
    stats
}

pub fn percentile(sorted: &[u64], p: f64) -> u64 {
    if sorted.is_empty() {
        return 0;
    }
    let position = (sorted.len() as f64 - 1.0) * p;
    let lower = position.floor() as usize;
    let upper = position.ceil() as usize;
    if lower == upper {
        sorted[lower.min(sorted.len() - 1)]
    } else {
        let weight = position - lower as f64;
        let value = sorted[lower] as f64 * (1.0 - weight) + sorted[upper] as f64 * weight;
        value.round() as u64
    }
}

pub fn stddev(values: &[u64], mean: f64) -> f64 {
    if values.len() < 3 {
        return 0.0;
    }
    let variance = values
        .iter()
        .map(|value| {
            let delta = *value as f64 - mean;
            delta * delta
        })
        .sum::<f64>()
        / values.len() as f64;
    variance.sqrt()
}

/// A bucket holding one run a harness refuses to price cannot be totalled at all: adding
/// up the rest would publish the priced runs' total as the bucket's cost and read the
/// unpriced ones as runs that were free.
pub(crate) fn bucket_cost(costs: &[RunCost], run_count: usize) -> Option<BucketCost> {
    if let Some(RunCost::Unpriced { harness }) = costs.iter().find(|cost| cost.is_unpriced()) {
        return Some(BucketCost::Unpriced {
            harness: harness.clone(),
        });
    }

    let priced: Vec<f64> = costs.iter().filter_map(RunCost::usd).collect();
    if priced.is_empty() {
        return None;
    }
    let usd = priced.iter().sum();
    match priced.len() == run_count {
        true => Some(BucketCost::Whole { usd }),
        false => Some(BucketCost::Partial {
            usd,
            runs: priced.len(),
        }),
    }
}

fn compute_scenario_deltas(scenarios: &[(ScenarioKind, MeasuredScenario)]) -> ScenarioDeltas {
    let with_skill = scenarios
        .iter()
        .find(|(kind, _)| *kind == ScenarioKind::WithSkill)
        .map(|(_, bench)| bench);
    let without_skill = scenarios
        .iter()
        .find(|(kind, _)| *kind == ScenarioKind::WithoutSkill)
        .map(|(_, bench)| bench);
    let old_skill = scenarios
        .iter()
        .find(|(kind, _)| *kind == ScenarioKind::OldSkill)
        .map(|(_, bench)| bench);

    ScenarioDeltas {
        with_skill_vs_without_skill: delta_between(with_skill, without_skill),
        with_skill_vs_old_skill: delta_between(with_skill, old_skill),
    }
}

fn delta_between(left: Option<&MeasuredScenario>, right: Option<&MeasuredScenario>) -> Option<ScenarioDelta> {
    let (left_timing, right_timing) = (&left?.completed_timing, &right?.completed_timing);
    let (left, right) = (&left?.benchmark, &right?.benchmark);
    if left.completed.run_count == 0 || right.completed.run_count == 0 {
        return None;
    }

    Some(ScenarioDelta {
        assertion_pass_rate: left.completed.assertions.pass_rate - right.completed.assertions.pass_rate,
        assertion_pass_rate_interval: difference_interval(&left.completed.assertions, &right.completed.assertions),
        run_pass_rate: left.completed.runs.pass_rate - right.completed.runs.pass_rate,
        run_pass_rate_interval: difference_interval(&left.completed.runs, &right.completed.runs),
        duration_ms_mean: left.completed.duration_ms.mean - right.completed.duration_ms.mean,
        tokens_total: diff_optional(left.completed.tokens.total, right.completed.tokens.total),
        cost_usd: diff_optional_f64(left_timing.whole_cost_usd(), right_timing.whole_cost_usd()),
        duration_ms_shift: Shift::between(&left_timing.per_run_duration_ms(), &right_timing.per_run_duration_ms()),
        cost_usd_per_run_shift: left_timing
            .per_run_cost_usd()
            .zip(right_timing.per_run_cost_usd())
            .and_then(|(left, right)| Shift::between(&left, &right)),
        input_tokens_per_run_shift: Shift::between(
            &left_timing.per_run_input_tokens(),
            &right_timing.per_run_input_tokens(),
        ),
        total_tokens_per_run_shift: Shift::between(
            &left_timing.per_run_total_tokens(),
            &right_timing.per_run_total_tokens(),
        ),
        left: arm_observations(left),
        right: arm_observations(right),
    })
}

/// Nothing when either side scored nothing: a difference against an arm with no draws
/// behind it has no width to report, and a missing interval says that where a very wide
/// one would read as a measurement.
fn difference_interval(left: &PassFailSummary, right: &PassFailSummary) -> Option<Interval> {
    let left = Proportion::observed(left.passed, left.failed)?;
    let right = Proportion::observed(right.passed, right.failed)?;
    Some(proportion::difference(left, right))
}

fn arm_observations(bench: &ScenarioBenchmark) -> ArmObservations {
    ArmObservations {
        runs: bench.completed.run_count,
        duration_median_ms: bench.completed.duration_ms.median,
        duration_mad_ms: bench.completed.duration_ms.mad,
    }
}

fn diff_optional(left: Option<u64>, right: Option<u64>) -> Option<i64> {
    match (left, right) {
        (Some(left), Some(right)) => Some(left as i64 - right as i64),
        _ => None,
    }
}

fn diff_optional_f64(left: Option<f64>, right: Option<f64>) -> Option<f64> {
    match (left, right) {
        (Some(left), Some(right)) => Some(left - right),
        _ => None,
    }
}

fn build_iteration_comparison(
    report_dir: &Path,
    report: &ReportForBenchmark,
    failed_runs: FailedRunsMode,
) -> Option<IterationComparison> {
    if let Some(iteration) = &report.report.iteration {
        if let Some(previous_id) = &iteration.previous_id {
            return compare_iteration_ids(report_dir, &report.runs, &iteration.id, previous_id, failed_runs);
        }
    }

    let mut iteration_ids: Vec<String> = report.runs.iter().filter_map(|run| run.iteration_id.clone()).collect();
    iteration_ids.sort();
    iteration_ids.dedup();

    if iteration_ids.len() >= 2 {
        let previous_id = iteration_ids[iteration_ids.len() - 2].clone();
        let current_id = iteration_ids[iteration_ids.len() - 1].clone();
        return compare_iteration_ids(report_dir, &report.runs, &current_id, &previous_id, failed_runs);
    }

    None
}

fn compare_iteration_ids(
    report_dir: &Path,
    runs: &[RunForBenchmark],
    current_id: &str,
    previous_id: &str,
    failed_runs: FailedRunsMode,
) -> Option<IterationComparison> {
    let current = measure_iteration(report_dir, runs, current_id, failed_runs);
    let previous = measure_iteration(report_dir, runs, previous_id, failed_runs);

    if current.is_empty() || previous.is_empty() {
        return None;
    }

    let by_scenario: BTreeMap<String, ScenarioDelta> = ScenarioKind::ALL
        .iter()
        .filter_map(|scenario| {
            let current_bench = current.get(scenario)?;
            let previous_bench = previous.get(scenario)?;
            delta_between(Some(current_bench), Some(previous_bench)).map(|delta| (scenario.as_str().to_string(), delta))
        })
        .collect();

    if by_scenario.is_empty() {
        return None;
    }

    Some(IterationComparison {
        current_iteration_id: current_id.to_string(),
        previous_iteration_id: previous_id.to_string(),
        by_scenario,
    })
}

fn measure_iteration(
    report_dir: &Path,
    runs: &[RunForBenchmark],
    iteration_id: &str,
    mode: FailedRunsMode,
) -> HashMap<ScenarioKind, MeasuredScenario> {
    let in_iteration = runs
        .iter()
        .filter(|run| run.iteration_id.as_deref() == Some(iteration_id));
    measure_scenarios(report_dir, in_iteration, mode)
        .into_iter()
        .filter(|(_, measured)| {
            let bench = &measured.benchmark;
            bench.completed.run_count > 0 || bench.failed.is_some() || bench.skipped.run_count > 0
        })
        .collect()
}

/// Whether the with_skill arm named by `scenarios` has any headroom left, and which cases
/// (already scored via `by_eval_scenario`) individually passed every assertion they were
/// drawn against.
///
/// `split` narrows the saturated case ids to that split; `None` reports across all of them,
/// matching the scope `scenarios` itself was aggregated at.
fn build_headroom(
    threshold: HeadroomThreshold,
    scenarios: &BTreeMap<String, ScenarioBenchmark>,
    by_eval_scenario: &[EvalScenarioAttemptRow],
    case_splits: &BTreeMap<String, EvalSplit>,
    split: Option<EvalSplit>,
) -> Option<HeadroomWarning> {
    let with_skill = ScenarioKind::WithSkill.as_str();
    let assertions = scenarios.get(with_skill).and_then(|scenario| {
        Proportion::observed(
            scenario.completed.assertions.passed,
            scenario.completed.assertions.failed,
        )
    });

    let saturated_case_ids = by_eval_scenario
        .iter()
        .filter(|row| row.scenario_id == with_skill)
        .filter(|row| row.pass_rate.min == 1.0)
        .filter(|row| match split {
            Some(split) => case_splits.get(&row.eval_case_id) == Some(&split),
            None => true,
        })
        .map(|row| row.eval_case_id.clone())
        .collect();

    evaluate_headroom(threshold, assertions, saturated_case_ids)
}

fn build_by_eval_scenario(
    report_dir: &Path,
    runs: &[RunForBenchmark],
    mode: FailedRunsMode,
) -> (Vec<EvalScenarioAttemptRow>, Vec<FlakyAssertionRecord>) {
    let mut groups: BTreeMap<(String, ScenarioKind), Vec<&RunForBenchmark>> = BTreeMap::new();
    for run in runs {
        if matches!(classify_run(run, mode), RunDisposition::Excluded) {
            continue;
        }
        groups
            .entry((run.eval_case_id.clone(), run.scenario_id))
            .or_default()
            .push(run);
    }

    let mut ledger = FlakinessLedger::default();
    let mut rows = Vec::new();
    for ((eval_case_id, scenario_id), group_runs) in groups {
        let mut pass_rates = Vec::new();
        for run in &group_runs {
            if !matches!(classify_run(run, mode), RunDisposition::Completed) {
                continue;
            }
            let sample = load_run_sample(report_dir, &run.paths.workspace);
            if sample.missing_grading {
                continue;
            }
            if let Some(grading) = sample.grading {
                let summary = grading_summary(&grading);
                if summary.total > 0 {
                    pass_rates.push(summary.pass_rate);
                }
                record_assertion_outcomes(&mut ledger, &eval_case_id, scenario_id, run.attempt, &grading);
            }
        }

        rows.push(EvalScenarioAttemptRow {
            eval_case_id,
            scenario_id: scenario_id.as_str().to_string(),
            attempt_count: group_runs.len() as u32,
            pass_rate: attempt_pass_rate_stats(&pass_rates),
            flaky_assertions: Vec::new(),
        });
    }

    let records = ledger.flaky_records();
    for row in &mut rows {
        row.flaky_assertions = records
            .iter()
            .filter(|record| record.eval_case_id == row.eval_case_id && record.scenario_id == row.scenario_id)
            .map(|record| record.assertion.clone())
            .collect();
    }

    (rows, records)
}

fn record_assertion_outcomes(
    ledger: &mut FlakinessLedger,
    eval_case_id: &str,
    scenario_id: ScenarioKind,
    attempt: u32,
    grading: &GradingFileInput,
) {
    for result in &grading.assertion_results {
        if !result.is_scored() {
            continue;
        }
        let Ok(key) = AssertionKey::parse(eval_case_id, scenario_id, &result.assertion) else {
            continue;
        };
        ledger.observe(key, attempt, result.passed);
    }
}

fn attempt_pass_rate_stats(pass_rates: &[f64]) -> AttemptPassRateStats {
    if pass_rates.is_empty() {
        return AttemptPassRateStats {
            mean: 0.0,
            variance: None,
            min: 0.0,
            max: 0.0,
        };
    }

    let min = pass_rates.iter().copied().fold(f64::INFINITY, f64::min);
    let max = pass_rates.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let mean = pass_rates.iter().sum::<f64>() / pass_rates.len() as f64;
    let variance = if pass_rates.len() >= 2 {
        Some(pass_rate_variance(pass_rates, mean))
    } else {
        None
    };

    AttemptPassRateStats {
        mean,
        variance,
        min,
        max,
    }
}

pub fn pass_rate_variance(pass_rates: &[f64], mean: f64) -> f64 {
    if pass_rates.is_empty() {
        return 0.0;
    }

    pass_rates
        .iter()
        .map(|rate| {
            let delta = *rate - mean;
            delta * delta
        })
        .sum::<f64>()
        / pass_rates.len() as f64
}

fn normalize_assertion_key(assertion: &str) -> String {
    assertion.trim().to_string()
}

fn build_iteration_summary(
    report_dir: &Path,
    runs: &[RunForBenchmark],
    flaky_assertions: Vec<FlakyAssertionRecord>,
    mode: FailedRunsMode,
) -> IterationSummary {
    let mut assertion_outcomes: BTreeMap<(String, String), (usize, usize)> = BTreeMap::new();
    let mut scenario_assertion_rates: BTreeMap<(ScenarioKind, String, String), (usize, usize)> = BTreeMap::new();

    for run in runs {
        if !matches!(classify_run(run, mode), RunDisposition::Completed) {
            continue;
        }
        let sample = load_run_sample(report_dir, &run.paths.workspace);
        let Some(grading) = &sample.grading else {
            continue;
        };
        for result in &grading.assertion_results {
            let assertion_key = normalize_assertion_key(&result.assertion);
            if assertion_key.is_empty() || !result.is_scored() {
                continue;
            }
            let key = (run.eval_case_id.clone(), assertion_key);
            let entry = assertion_outcomes.entry(key.clone()).or_insert((0, 0));
            if result.passed {
                entry.0 += 1;
            } else {
                entry.1 += 1;
            }
            let scenario_entry = scenario_assertion_rates
                .entry((run.scenario_id, key.0, key.1))
                .or_insert((0, 0));
            if result.passed {
                scenario_entry.0 += 1;
            } else {
                scenario_entry.1 += 1;
            }
        }
    }

    let always_pass = assertion_outcomes
        .iter()
        .filter(|(_, (passed, failed))| *passed > 0 && *failed == 0)
        .map(|((eval_case_id, assertion), _)| format!("{eval_case_id}: {assertion}"))
        .collect();

    let always_fail = assertion_outcomes
        .iter()
        .filter(|(_, (passed, failed))| *failed > 0 && *passed == 0)
        .map(|((eval_case_id, assertion), _)| format!("{eval_case_id}: {assertion}"))
        .collect();

    let assertion_pairs: Vec<(String, String)> = scenario_assertion_rates
        .keys()
        .map(|(_, eval_case_id, assertion)| (eval_case_id.clone(), assertion.clone()))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let helped_by_skill: Vec<String> = assertion_pairs
        .into_iter()
        .filter_map(|(eval_case_id, assertion)| {
            let with_rates = scenario_pass_rate(
                &scenario_assertion_rates,
                ScenarioKind::WithSkill,
                &eval_case_id,
                &assertion,
            )?;
            let without_rates = scenario_pass_rate(
                &scenario_assertion_rates,
                ScenarioKind::WithoutSkill,
                &eval_case_id,
                &assertion,
            )?;
            (with_rates > without_rates).then(|| format!("{eval_case_id}: {assertion}"))
        })
        .collect();

    let timing_outliers = detect_metric_outliers(report_dir, runs, mode, MetricKind::Duration);
    let token_outliers = detect_metric_outliers(report_dir, runs, mode, MetricKind::Tokens);

    IterationSummary {
        always_pass,
        always_fail,
        helped_by_skill,
        flaky_assertions,
        timing_outliers,
        token_outliers,
    }
}

fn scenario_pass_rate(
    rates: &BTreeMap<(ScenarioKind, String, String), (usize, usize)>,
    scenario: ScenarioKind,
    eval_case_id: &str,
    assertion: &str,
) -> Option<f64> {
    let (passed, failed) = rates.get(&(scenario, eval_case_id.to_string(), assertion.to_string()))?;
    let total = passed + failed;
    if total == 0 {
        None
    } else {
        Some(*passed as f64 / total as f64)
    }
}

enum MetricKind {
    Duration,
    Tokens,
}

struct BenchmarkRunOrigin {
    run_id: String,
    eval_case_id: String,
    attempt: u32,
}

fn detect_metric_outliers(
    report_dir: &Path,
    runs: &[RunForBenchmark],
    mode: FailedRunsMode,
    kind: MetricKind,
) -> Vec<MetricOutlier> {
    let mut samples = Vec::new();
    for run in runs {
        if !matches!(classify_run(run, mode), RunDisposition::Completed) {
            continue;
        }
        let sample = load_run_sample(report_dir, &run.paths.workspace);
        let Some(timing) = &sample.timing else {
            continue;
        };
        let value = match kind {
            MetricKind::Duration => timing.duration_ms,
            MetricKind::Tokens => timing.total_tokens,
        };
        if let Some(value) = value {
            samples.push(MetricSample::new(
                run.scenario_id,
                BenchmarkRunOrigin {
                    run_id: run.id.clone(),
                    eval_case_id: run.eval_case_id.clone(),
                    attempt: run.attempt,
                },
                value,
            ));
        }
    }

    dispersion::outliers(samples)
        .into_iter()
        .map(|outlier| {
            let (sample, spread) = outlier.into_parts();
            let (scenario, origin, value) = sample.into_parts();
            MetricOutlier {
                run_id: origin.run_id,
                eval_case_id: origin.eval_case_id,
                scenario_id: scenario.as_str().to_string(),
                attempt: origin.attempt,
                value,
                median: spread.centre(),
                mad: spread.spread(),
            }
        })
        .collect()
}

impl ScenarioKind {
    const ALL: [ScenarioKind; 3] = [
        ScenarioKind::WithSkill,
        ScenarioKind::WithoutSkill,
        ScenarioKind::OldSkill,
    ];
}

#[cfg(test)]
#[path = "benchmark_tests.rs"]
mod tests;
