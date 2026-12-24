//! Spans, evaluation events and counters for grading, and the CLI client span
//! every eval subcommand that starts a helper process records it under.

mod constants;
pub(crate) use constants::CASE_SCORE_EVALUATION;
use constants::{NONZERO_EXIT, SIGNALED, SPAWN_FAILED};
use std::path::Path;
use std::process::{Command, ExitStatus};

use opentelemetry::trace::TraceContextExt;
use opentelemetry::KeyValue;
use opentelemetry_semantic_conventions::attribute::{
    ERROR_TYPE, PROCESS_EXECUTABLE_NAME, PROCESS_EXIT_CODE, PROCESS_PID,
};
use tracing::field::Empty;
use tracing_opentelemetry::OpenTelemetrySpanExt;

use super::{AssertionGradeResult, AssertionOutcome};
use crate::agentskills::evals::EvalError;
use crate::agentskills::span_reference::SpanReference;
use crate::telemetry::propagation::inject_std_command;
use crate::telemetry::semconv::generated::attributes::{
    GEN_AI_EVALUATION_EXPLANATION, GEN_AI_EVALUATION_NAME, GEN_AI_EVALUATION_SCORE_LABEL, GEN_AI_EVALUATION_SCORE_VALUE,
};
use crate::telemetry::semconv::trg::{
    EVAL_ASSERTIONS_METRIC, EVAL_CASE_ID, EVAL_GRADER_KIND, EVAL_REPLAYED, EVAL_RUN_ID,
};
use crate::telemetry::{ContentCapture, LOGS_ONLY_TARGET};

pub(crate) fn record_error(span: &tracing::Span, error_type: &str) {
    span.record(ERROR_TYPE, error_type);
    span.record("otel.status_code", "ERROR");
}

pub(crate) fn eval_error_type(error: &EvalError) -> &'static str {
    match error {
        EvalError::Io(_) => "io",
        EvalError::Json(_) => "json",
        EvalError::Validation(_) | EvalError::Feedback(_) => "validation",
    }
}

/// Marks `span` failed when `result` is an error, so a phase that aborted
/// reads as failed in the trace.
pub(crate) fn record_result<T>(span: &tracing::Span, result: &Result<T, EvalError>) {
    if let Err(error) = result {
        record_error(span, eval_error_type(error));
    }
}

/// An INFO span named `$name` that a failed phase can mark with `error.type`.
macro_rules! phase_span {
    ($name:literal) => {
        tracing::info_span!(
            $name,
            "otel.status_code" = tracing::field::Empty,
            { opentelemetry_semantic_conventions::attribute::ERROR_TYPE } = tracing::field::Empty,
        )
    };
}
pub(crate) use phase_span;

/// Runs `work` inside `span`, marking it failed when `work` fails.
pub(crate) fn phase<T>(span: tracing::Span, work: impl FnOnce() -> Result<T, EvalError>) -> Result<T, EvalError> {
    let result = span.in_scope(work);
    record_result(&span, &result);
    result
}

/// Links `span` to a span an earlier invocation recorded, when it recorded one.
pub(crate) fn link_to(span: &tracing::Span, reference: Option<&SpanReference>) {
    if let Some(reference) = reference {
        span.add_link(reference.span_context());
    }
}

/// One helper process (a grader or judge script, a real MCP server) as an OTel
/// CLI client span. Only the executable's file name is recorded: a script
/// path can name a home directory and its arguments can carry anything.
pub(crate) struct CliSpan(tracing::Span);

impl CliSpan {
    pub(crate) fn start(program: &str) -> Self {
        let executable = Path::new(program)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or(program)
            .to_string();
        Self(tracing::info_span!(
            "process",
            "otel.name" = executable.as_str(),
            "otel.kind" = "client",
            "otel.status_code" = Empty,
            { PROCESS_EXECUTABLE_NAME } = executable.as_str(),
            { PROCESS_PID } = Empty,
            { PROCESS_EXIT_CODE } = Empty,
            { ERROR_TYPE } = Empty,
        ))
    }

    pub(crate) fn span(&self) -> &tracing::Span {
        &self.0
    }

    /// Hands this span's trace context to the process through `TRACEPARENT`.
    pub(crate) fn inject(&self, command: &mut Command) {
        self.0.in_scope(|| inject_std_command(command));
    }

    pub(crate) fn spawned(&self, pid: u32) {
        self.0.record(PROCESS_PID, i64::from(pid));
    }

    pub(crate) fn spawn_failed(&self) {
        record_error(&self.0, SPAWN_FAILED);
    }

    pub(crate) fn exited(&self, status: &ExitStatus) {
        match status.code() {
            Some(code) => {
                self.0.record(PROCESS_EXIT_CODE, code);
                if code != 0 {
                    record_error(&self.0, NONZERO_EXIT);
                }
            }
            None => record_error(&self.0, SIGNALED),
        }
    }

    pub(crate) fn failed(&self, error_type: &str) {
        record_error(&self.0, error_type);
    }
}

#[path = "telemetry_types/__type_1_evaluationlabel.rs"]
mod __type_1_evaluationlabel;
pub(crate) use self::__type_1_evaluationlabel::EvaluationLabel;

#[path = "telemetry_types/__type_2_provenance.rs"]
mod __type_2_provenance;
pub(crate) use self::__type_2_provenance::Provenance;

#[path = "telemetry_types/__type_3_evaluation.rs"]
mod __type_3_evaluation;
pub(crate) use self::__type_3_evaluation::Evaluation;

/// Counts one graded assertion under its label and grader kind.
pub(crate) fn count_assertion(result: &AssertionGradeResult, grader_kind: &str) {
    opentelemetry::global::meter("trg")
        .u64_counter(EVAL_ASSERTIONS_METRIC)
        .with_unit("{assertion}")
        .build()
        .add(
            1,
            &[
                KeyValue::new(GEN_AI_EVALUATION_SCORE_LABEL, EvaluationLabel::of(result).as_str()),
                KeyValue::new(EVAL_GRADER_KIND, grader_kind.to_string()),
            ],
        );
}

#[cfg(test)]
pub(crate) mod testing;

#[cfg(test)]
#[path = "telemetry_tests.rs"]
mod tests;
