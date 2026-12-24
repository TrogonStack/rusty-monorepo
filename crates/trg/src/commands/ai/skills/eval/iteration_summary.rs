use std::path::PathBuf;

use crate::agentskills::benchmark::FailedRunsMode;
use crate::agentskills::efficiency::{EfficiencyMetric, EfficiencyTolerances, IncreaseTolerance};
use crate::agentskills::headroom::HeadroomThreshold;
use crate::agentskills::iteration_summary::{
    build_iteration_summary_document, print_human_summary, recommendation_label, write_iteration_summary,
    IterationSummaryOptions, KeepOrRevertSection, Recommendation,
};
use crate::exit_code::ExitCode;
use crate::fs::FileSystem;
use crate::output::OutputFormat;
use clap::{Args, ValueEnum};

use super::print_report_dir;

/// A keep-or-revert verdict that should fail the command for CI.
///
/// Unset gates on nothing: a first iteration with no `--previous-report-dir` to compare against has no
/// verdict to match, so it always exits successfully regardless of `--fail-on`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
#[value(rename_all = "snake_case")]
pub enum FailOn {
    /// The test split regressed against `--previous-report-dir`.
    Revert,
    /// The train split improved while the test split did not, which is what a skill that
    /// learned the suite instead of the task looks like.
    Overfitting,
    /// A split's with_skill runs cost more per run than `--max-cost-increase` allows.
    CostRegression,
    /// A split's with_skill runs took longer per run than `--max-duration-increase` allows.
    LatencyRegression,
    /// A split's with_skill runs spent more total tokens per run than
    /// `--max-token-increase` allows.
    TokenRegression,
}

impl FailOn {
    /// Why this gate fired against `section`, or nothing when it did not.
    fn reason(self, section: &KeepOrRevertSection) -> Option<String> {
        let recommendation_gate = |expected: Recommendation| {
            (section.recommendation == expected).then(|| {
                format!(
                    "recommendation is {}, which --fail-on was told to fail on",
                    recommendation_label(section.recommendation)
                )
            })
        };
        let efficiency_gate = |metric: EfficiencyMetric| {
            let splits = section.efficiency.as_ref()?.regressed_splits(metric);
            (!splits.is_empty()).then(|| {
                let names: Vec<&str> = splits.iter().map(|split| split.as_str()).collect();
                format!(
                    "{} regressed on the {} split, which --fail-on was told to fail on",
                    metric.as_str(),
                    names.join(", ")
                )
            })
        };
        match self {
            Self::Revert => recommendation_gate(Recommendation::Revert),
            Self::Overfitting => recommendation_gate(Recommendation::SuspectedOverfitting),
            Self::CostRegression => efficiency_gate(EfficiencyMetric::Cost),
            Self::LatencyRegression => efficiency_gate(EfficiencyMetric::Duration),
            Self::TokenRegression => efficiency_gate(EfficiencyMetric::Tokens),
        }
    }
}

#[path = "iteration_summary_types/__type_1_iterationsummaryargs.rs"]
mod __type_1_iterationsummaryargs;
pub use self::__type_1_iterationsummaryargs::IterationSummaryArgs;
