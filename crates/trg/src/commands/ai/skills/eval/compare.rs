use std::path::PathBuf;

use clap::{Args, ValueEnum};
use serde::Serialize;

use crate::agentskills::compare::{run_comparisons, CompareOptions, ComparisonRecord, JudgeKind, ScenarioPair};
use crate::agentskills::eval_suite_drift::{
    detect_eval_suite_drift_snapshots, load_report_drift_snapshot, maybe_emit_eval_suite_drift_warning,
    EvalSuiteDriftWarning,
};
use crate::agentskills::iteration_summary::detect_previous_report_dir;
use crate::agentskills::judge::JudgeProvider;
use crate::exit_code::ExitCode;
use crate::fs::FileSystem;
use crate::output::OutputFormat;

#[derive(Copy, Clone, Debug, ValueEnum)]
pub enum CompareJudge {
    None,
    Llm,
    Script,
}

impl From<CompareJudge> for JudgeKind {
    fn from(value: CompareJudge) -> Self {
        match value {
            CompareJudge::None => Self::None,
            CompareJudge::Llm => Self::Llm,
            CompareJudge::Script => Self::Script,
        }
    }
}

#[path = "compare_types/__type_1_comparejsonoutput.rs"]
mod __type_1_comparejsonoutput;
pub use self::__type_1_comparejsonoutput::CompareJsonOutput;

#[path = "compare_types/__type_2_compareargs.rs"]
mod __type_2_compareargs;
pub use self::__type_2_compareargs::CompareArgs;

fn collect_eval_suite_drift_warnings(
    report_dir: &std::path::Path,
    previous_override: Option<&std::path::Path>,
    allow_eval_suite_drift: bool,
) -> Result<Vec<EvalSuiteDriftWarning>, crate::agentskills::evals::EvalError> {
    let current = load_report_drift_snapshot(report_dir)?;
    let previous = match previous_override {
        Some(dir) => Some(load_report_drift_snapshot(dir)?),
        None => detect_previous_report_dir(report_dir, current.iteration)
            .map(|previous| previous.drift_snapshot())
            .transpose()?,
    };

    let Some(previous) = previous else {
        return Ok(Vec::new());
    };

    let drift = detect_eval_suite_drift_snapshots(&current, &previous);
    maybe_emit_eval_suite_drift_warning(drift.as_ref(), allow_eval_suite_drift);

    Ok(drift
        .as_ref()
        .map(|report| vec![EvalSuiteDriftWarning::from(report)])
        .unwrap_or_default())
}

#[cfg(test)]
#[path = "compare_tests.rs"]
mod tests;
