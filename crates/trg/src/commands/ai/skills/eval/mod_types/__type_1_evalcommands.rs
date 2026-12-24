#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Subcommand)]
pub enum EvalCommands {
    /// Run skill evals and write an artifact bundle
    Run(Box<RunArgs>),
    /// Grade a completed eval report bundle
    Grade(GradeArgs),
    /// Verify a generated eval bundle
    Verify(VerifyArgs),
    /// Scaffold evals/evals.json for a skill directory
    Init(InitArgs),
    /// Aggregate grading and timing artifacts into benchmark.json
    Benchmark(BenchmarkArgs),
    /// Summarize assertion stability, skill impact, flakiness, and metric outliers
    IterationSummary(IterationSummaryArgs),
    /// Manage human review feedback artifacts
    Feedback(FeedbackArgs),
    /// Check graders against human-labelled verdicts
    GraderAgreement(GraderAgreementArgs),
    /// Blindly compare scenario outputs within a report directory
    Compare(CompareArgs),
    /// Build an improvement bundle from a prior iteration for skill revision
    NextIteration(NextIterationArgs),
    /// Serve one mocked mcp server's tools over stdio from a resolved mock set
    ///
    /// Not meant to be typed by hand: a run's generated `--mcp-config` is the only caller,
    /// so this is hidden from `--help`.
    #[command(hide = true)]
    MockServer(MockServerArgs),
    /// Render a local-only, self-contained HTML report over a report bundle
    HtmlReport(HtmlReportArgs),
    /// Start a real, operator-declared MCP server and record its answers as fixed mocks
    RecordMcp(RecordMcpArgs),
    /// Check whether a stronger configuration scored higher across ordered report bundles
    Scaling(ScalingArgs),
    /// Replay a finished report bundle as OpenTelemetry traces and evaluation events
    Export(ExportArgs),
}
