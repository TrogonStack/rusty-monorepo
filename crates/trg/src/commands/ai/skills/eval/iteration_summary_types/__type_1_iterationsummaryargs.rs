#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Args)]
#[command(after_help = "\
Examples:

  $ trg ai skills eval iteration-summary --report-dir ./artifacts/my-skill/20260526T120000Z-abc

  $ trg ai skills eval iteration-summary --report-dir ./report --previous-report-dir ./artifacts/my-skill/prior-report

  $ trg ai skills eval iteration-summary --report-dir ./report --output-format json --failed-runs exclude

  $ trg ai skills eval iteration-summary --report-dir ./report --fail-on revert,overfitting

  $ trg ai skills eval iteration-summary --report-dir ./report --fail-on revert,cost_regression --max-cost-increase 0.1
")]
pub struct IterationSummaryArgs {
    #[arg(long, help = "Path to the report directory containing report.json")]
    pub report_dir: PathBuf,

    #[arg(
        long,
        value_name = "REPORT_DIR",
        help = "Previous iteration report directory for cross-iteration comparison (auto-detected when omitted)"
    )]
    pub previous_report_dir: Option<PathBuf>,

    #[arg(
        long,
        value_enum,
        default_value_t = FailedRunsMode::Bucket,
        help = "How to treat runner failures when aggregating pass rates"
    )]
    pub failed_runs: FailedRunsMode,

    #[arg(
        long,
        value_enum,
        default_value_t = OutputFormat::Text,
        help = "Render the result as a human-readable table or as the iteration-summary.json document on stdout"
    )]
    pub output_format: OutputFormat,

    #[arg(
        long,
        value_enum,
        value_delimiter = ',',
        value_name = "VERDICT",
        help = "Exit with a gate failure on any of these keep-or-revert verdicts: revert, overfitting, cost_regression, latency_regression, token_regression. Comma-separated; unset never gates"
    )]
    pub fail_on: Vec<FailOn>,

    #[arg(
        long,
        value_name = "PROPORTION",
        default_value_t = IncreaseTolerance::default(),
        help = "Per-run cost increase over the previous iteration's median, as a proportion of it, that still does not count as a cost regression"
    )]
    pub max_cost_increase: IncreaseTolerance,

    #[arg(
        long,
        value_name = "PROPORTION",
        default_value_t = IncreaseTolerance::default(),
        help = "Per-run duration increase over the previous iteration's median, as a proportion of it, that still does not count as a latency regression"
    )]
    pub max_duration_increase: IncreaseTolerance,

    #[arg(
        long,
        value_name = "PROPORTION",
        default_value_t = IncreaseTolerance::default(),
        help = "Per-run total token increase over the previous iteration's median, as a proportion of it, that still does not count as a token regression"
    )]
    pub max_token_increase: IncreaseTolerance,

    #[arg(
        long,
        value_name = "PROPORTION",
        default_value_t = HeadroomThreshold::default(),
        help = "The with_skill arm's Wilson lower bound is reported as saturated at or above this proportion in (0, 1]"
    )]
    pub headroom_threshold: HeadroomThreshold,

    #[arg(
        long,
        help = "Drop test-split eval case ids and assertion text from the output, keeping only aggregate counts, deltas and intervals; for a caller whose keep-or-revert decision must not be shaped by the held-out split"
    )]
    pub withhold_test_detail: bool,
}

impl IterationSummaryArgs {
    #[cfg_attr(
        dylint_lib = "trogon_dylint_lints",
        expect(
            debug_remnants,
            reason = "This function renders the CLI response or an operator action on its designated stream; tracing must not replace that output"
        )
    )]
    pub fn handle(self, _fs: &impl FileSystem) -> ExitCode {
        let options = IterationSummaryOptions {
            failed_runs: self.failed_runs,
            previous_report_dir: self.previous_report_dir,
            headroom_threshold: self.headroom_threshold,
            withhold_test_detail: self.withhold_test_detail,
            efficiency_tolerances: EfficiencyTolerances {
                cost: self.max_cost_increase,
                duration: self.max_duration_increase,
                tokens: self.max_token_increase,
            },
        };

        let document = match build_iteration_summary_document(&self.report_dir, options) {
            Ok(document) => document,
            Err(error) => {
                eprintln!("Failed to build iteration summary: {error}");
                return ExitCode::InfrastructureFailure;
            }
        };

        if let Err(error) = write_iteration_summary(&self.report_dir, &document) {
            eprintln!("Failed to write iteration-summary.json: {error}");
            return ExitCode::InfrastructureFailure;
        }

        if self.output_format.is_json() {
            match serde_json::to_string_pretty(&document) {
                Ok(json) => println!("{json}"),
                Err(error) => {
                    eprintln!("Failed to serialize iteration summary: {error}");
                    return ExitCode::InfrastructureFailure;
                }
            }
        } else {
            print_human_summary(&document);
            print_report_dir(&self.report_dir);
        }

        let reasons: Vec<String> = match &document.keep_or_revert {
            Some(section) => self
                .fail_on
                .iter()
                .filter_map(|fail_on| fail_on.reason(section))
                .collect(),
            None => Vec::new(),
        };
        for reason in &reasons {
            eprintln!("iteration-summary: {reason}");
        }

        ExitCode::from_gate(reasons.is_empty())
    }
}
