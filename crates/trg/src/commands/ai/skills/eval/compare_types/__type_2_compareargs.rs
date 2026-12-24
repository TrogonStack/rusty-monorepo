#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Args)]
#[command(after_help = "\
Examples:

  $ trg ai skills eval compare --report-dir ./artifacts/my-skill/20260526T120000Z-abc

  $ trg ai skills eval compare --report-dir ./report --pair with_skill:without_skill --judge none

  $ trg ai skills eval compare --report-dir ./report --pair with_skill:old_skill --emit-comparison-json

  $ trg ai skills eval compare --report-dir ./report --previous-report-dir ./artifacts/my-skill/prior-report --output-format json
")]
pub struct CompareArgs {
    #[arg(long, help = "Path to a generated eval report directory containing report.json")]
    pub report_dir: PathBuf,

    #[arg(
        long,
        value_name = "REPORT_DIR",
        help = "Previous iteration report directory for cross-iteration drift detection (auto-detected when omitted)"
    )]
    pub previous_report_dir: Option<PathBuf>,

    #[arg(
        long,
        value_name = "A:B",
        help = "Scenario pair to compare (repeatable). Each side is with_skill, without_skill, or old_skill."
    )]
    pub pair: Vec<String>,

    #[arg(long, value_enum, default_value_t = CompareJudge::None)]
    pub judge: CompareJudge,

    #[arg(
        long,
        value_enum,
        default_value_t = JudgeProvider::default(),
        help = "Judge backend for --judge llm. 'compatible' addresses any OpenAI-compatible endpoint through TRG_JUDGE_BASE_URL and TRG_JUDGE_API_KEY."
    )]
    pub judge_provider: JudgeProvider,

    #[arg(
        long,
        value_name = "MODEL",
        help = "Model identifier for LLM judging. Defaults to TRG_JUDGE_MODEL."
    )]
    pub judge_model: Option<String>,

    #[arg(
        long,
        value_name = "COMMAND",
        help = "External judge command (reads JSON from stdin, writes JSON to stdout)"
    )]
    pub judge_command: Option<String>,

    #[arg(long, help = "Write comparison.json under iteration layout directories when present")]
    pub emit_comparison_json: bool,

    #[arg(
        long,
        help = "Suppress the warning when the eval suite hash differs from the previous iteration report"
    )]
    pub allow_eval_suite_drift: bool,

    #[arg(
        long,
        value_enum,
        default_value_t = OutputFormat::Text,
        help = "Render the result as a human summary or as a machine-readable document"
    )]
    pub output_format: OutputFormat,
}

impl CompareArgs {
    #[cfg_attr(
        dylint_lib = "trogon_dylint_lints",
        expect(
            debug_remnants,
            reason = "This function renders the CLI response or an operator action on its designated stream; tracing must not replace that output"
        )
    )]
    pub fn handle(self, _fs: &impl FileSystem) -> ExitCode {
        let pairs = match self
            .pair
            .iter()
            .map(|raw| ScenarioPair::parse(raw))
            .collect::<Result<Vec<_>, _>>()
        {
            Ok(pairs) => pairs,
            Err(error) => {
                eprintln!("Invalid comparison pair: {error}");
                return ExitCode::InfrastructureFailure;
            }
        };

        let warnings = match collect_eval_suite_drift_warnings(
            &self.report_dir,
            self.previous_report_dir.as_deref(),
            self.allow_eval_suite_drift,
        ) {
            Ok(warnings) => warnings,
            Err(error) => {
                eprintln!("Failed to check eval suite drift: {error}");
                return ExitCode::InfrastructureFailure;
            }
        };

        match run_comparisons(
            &self.report_dir,
            CompareOptions {
                pairs,
                judge: self.judge.into(),
                judge_provider: self.judge_provider,
                judge_model: self.judge_model,
                judge_command: self.judge_command,
                emit_comparison_json: self.emit_comparison_json,
            },
        ) {
            Ok(records) => {
                if self.output_format.is_json() {
                    let output = CompareJsonOutput {
                        report_dir: self.report_dir.display().to_string(),
                        comparisons: records,
                        warnings,
                    };
                    match serde_json::to_string_pretty(&output) {
                        Ok(json) => println!("{json}"),
                        Err(error) => {
                            eprintln!("Failed to serialize compare output: {error}");
                            return ExitCode::InfrastructureFailure;
                        }
                    }
                } else if records.is_empty() {
                    println!("Comparison skipped");
                } else {
                    println!("Compared {} eval/pair record(s)", records.len());
                }
                ExitCode::Success
            }
            Err(error) => {
                eprintln!("Comparison failed: {error}");
                ExitCode::InfrastructureFailure
            }
        }
    }
}
