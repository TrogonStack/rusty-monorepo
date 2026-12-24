mod constants;
use constants::{GATE_FAILED, INVALID_SKILL, INVALID_SUITE};
use std::path::{Path, PathBuf};

use crate::agentskills::ci::{
    collect_case_scores_in_workspace, collect_failed_assertions_in_workspace, collect_workspace_metrics,
    emit_github_annotations, find_report_dir, print_human_summary, run_ci_checks, EvalCommandJsonOutput,
};
use crate::agentskills::evals::{
    check_eval_suite, check_workspace, lint_eval_suite_fixtures, print_eval_lint_warnings, EvalCheckOptions,
    EvalDirName, EvalLintOptions, WorkspaceCheckOptions,
};
use crate::agentskills::grading::telemetry::{eval_error_type, phase, phase_span, record_error};
use crate::agentskills::schemas::{validate_report_bundle_schemas, SchemaValidation};
use crate::exit_code::ExitCode;
use crate::fs::FileSystem;
use crate::output::OutputFormat;
use clap::{Args, ValueEnum};

use super::ci_args::EvalCiArgs;
use super::print_report_dir;

#[derive(Copy, Clone, Debug, ValueEnum)]
pub enum VerifyMode {
    /// Tolerate missing grading files and surface failed assertions without erroring.
    Lenient,
    /// Require at least one grading.json and fail on failed assertions.
    Strict,
}

impl VerifyMode {
    fn into_workspace_options(self) -> WorkspaceCheckOptions {
        match self {
            Self::Lenient => WorkspaceCheckOptions {
                require_grading: false,
                fail_on_failed_assertions: false,
            },
            Self::Strict => WorkspaceCheckOptions {
                require_grading: true,
                fail_on_failed_assertions: true,
            },
        }
    }

    fn requires_graders(self) -> bool {
        matches!(self, Self::Strict)
    }

    /// Why this build cannot honour the mode it was asked for, when it cannot.
    ///
    /// Strict mode's whole claim is that the bundle was held against the schemas that
    /// describe it. A build with the validator compiled out would pass every artifact
    /// without reading one and still exit clean, so the operator would take a verdict
    /// nobody reached. Refusing says which of the two happened.
    fn refusal(self, validation: SchemaValidation) -> Option<String> {
        match (self, validation) {
            (Self::Strict, SchemaValidation::Absent) => Some(
                "--mode strict cannot verify this bundle: this build of trg was compiled without the 'schema-validation' feature, so every artifact would pass unexamined and a clean exit would say nothing about the bundle. Rebuild with the feature to verify, or use --mode lenient and do not read its result as a schema check."
                    .to_string(),
            ),
            _ => None,
        }
    }
}

#[path = "verify_types/__type_1_verifyargs.rs"]
mod __type_1_verifyargs;
pub use self::__type_1_verifyargs::VerifyArgs;

#[cfg(test)]
#[path = "verify_tests.rs"]
mod tests;
