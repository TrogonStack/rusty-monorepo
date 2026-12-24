//! Spans and metrics for one attempt at a run: preparing its workspace, invoking the
//! harness, and recording what came back.
//!
//! What goes on a span is what describes the step, never what it carried: no argv, no
//! prompt, no environment. Tool arguments and results reach a span only when the
//! operator opted into GenAI content capture.

use opentelemetry::metrics::Histogram;
use opentelemetry::KeyValue;
use opentelemetry_semantic_conventions::attribute::{
    ERROR_TYPE, PROCESS_EXECUTABLE_NAME, PROCESS_EXIT_CODE, PROCESS_PID,
};
use tracing::field::Empty;
use tracing_opentelemetry::OpenTelemetrySpanExt;

use super::harness_spans::{self, HarnessStream, Reconstruction, StreamEnd};
use super::{capture_capped, CapWatch, CapturedProcess, EvalRunOutcome, RunStatus, Runner, RunnerError};
use crate::agentskills::budget::RunCaps;
use crate::agentskills::budget::RunCost;
use crate::telemetry::propagation::inject_std_command;
use crate::telemetry::semconv::generated::attributes::{
    gen_ai_operation_name, gen_ai_provider_name, GEN_AI_AGENT_NAME, GEN_AI_OPERATION_NAME, GEN_AI_PROVIDER_NAME,
    GEN_AI_REQUEST_MODEL, GEN_AI_RESPONSE_MODEL, GEN_AI_TOOL_NAME, GEN_AI_USAGE_CACHE_READ_INPUT_TOKENS,
    GEN_AI_USAGE_CACHE_WRITE_INPUT_TOKENS, GEN_AI_USAGE_INPUT_TOKENS, GEN_AI_USAGE_OUTPUT_TOKENS,
};
use crate::telemetry::semconv::generated::metrics::{
    GEN_AI_EXECUTE_TOOL_DURATION, GEN_AI_INVOKE_AGENT_DURATION, GEN_AI_INVOKE_AGENT_INFERENCE_CALLS,
    GEN_AI_INVOKE_AGENT_TOOL_CALLS,
};
use crate::telemetry::semconv::trg::{EVAL_COST_USD, EVAL_HARNESS_API_DURATION_MS, EVAL_HARNESS_DURATION_MS};
use crate::telemetry::ContentCapture;

/// Why a span is marked failed, as its low-cardinality `error.type`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureType {
    NonzeroExit,
    Signaled,
    Timeout,
    SpawnFailed,
    Io,
    InvalidOutput,
    UnsupportedScenario,
    Json,
    /// The harness exited cleanly but reported the run itself failed.
    HarnessError,
    /// A cap on the run's tool calls or turns stopped the harness.
    BudgetExhausted,
}

impl FailureType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NonzeroExit => "nonzero_exit",
            Self::Signaled => "signaled",
            Self::Timeout => "timeout",
            Self::SpawnFailed => "spawn_failed",
            Self::Io => "io",
            Self::InvalidOutput => "invalid_output",
            Self::UnsupportedScenario => "unsupported_scenario",
            Self::Json => "json",
            Self::HarnessError => "harness_error",
            Self::BudgetExhausted => "budget_exhausted",
        }
    }

    pub(crate) fn of_exit(code: Option<i32>) -> Option<Self> {
        match code {
            Some(0) => None,
            Some(_) => Some(Self::NonzeroExit),
            None => Some(Self::Signaled),
        }
    }
}

impl RunnerError {
    pub fn failure_type(&self) -> FailureType {
        match self {
            Self::Io(_) => FailureType::Io,
            Self::Json(_) => FailureType::Json,
            Self::UnsupportedScenario(_) => FailureType::UnsupportedScenario,
            Self::Spawn { .. } => FailureType::SpawnFailed,
            Self::InvalidOutput { .. } | Self::InvalidOutputSource { .. } => FailureType::InvalidOutput,
        }
    }
}

fn record_error(span: &tracing::Span, failure: FailureType) {
    span.record(ERROR_TYPE, failure.as_str());
    span.record("otel.status_code", "ERROR");
}

/// An internal span around one step of an attempt.
pub(crate) fn step_span(name: &'static str) -> tracing::Span {
    tracing::info_span!(
        "attempt step",
        "otel.name" = name,
        "otel.kind" = "internal",
        "otel.status_code" = Empty,
        { ERROR_TYPE } = Empty,
    )
}

/// Runs `work` inside a step span named `name`, marking the span failed when it fails.
pub(crate) fn in_step<T>(name: &'static str, work: impl FnOnce() -> Result<T, RunnerError>) -> Result<T, RunnerError> {
    let span = step_span(name);
    let result = span.in_scope(work);
    if let Err(error) = &result {
        record_error(&span, error.failure_type());
    }
    result
}

#[path = "telemetry_types/__type_1_cliprocessspan.rs"]
mod __type_1_cliprocessspan;
pub(crate) use self::__type_1_cliprocessspan::CliProcessSpan;

impl Runner {
    /// `gen_ai.provider.name` for the model behind this harness. cursor-agent and trogonai-agent route
    /// to several providers and name none on their streams, so each is reported as itself.
    pub fn gen_ai_provider(self) -> &'static str {
        match self {
            Self::ClaudeCode => gen_ai_provider_name::ANTHROPIC,
            Self::Codex => gen_ai_provider_name::OPENAI,
            Self::CursorAgent => "cursor",
            Self::TrogonaiAgent => "trogonai",
            Self::OpenCode => "opencode",
            Self::Pi => "pi",
        }
    }
}

#[path = "telemetry_types/__type_2_harnesstraces.rs"]
mod __type_2_harnesstraces;
pub use self::__type_2_harnesstraces::HarnessTraces;

#[path = "telemetry_types/__type_3_agentinvocation.rs"]
mod __type_3_agentinvocation;
pub(crate) use self::__type_3_agentinvocation::AgentInvocation;

struct Instruments {
    invoke_agent_duration: Histogram<f64>,
    tool_calls: Histogram<u64>,
    inference_calls: Histogram<u64>,
    execute_tool_duration: Histogram<f64>,
}

fn instruments() -> Instruments {
    let meter = opentelemetry::global::meter("trg");
    Instruments {
        invoke_agent_duration: meter.f64_histogram(GEN_AI_INVOKE_AGENT_DURATION).with_unit("s").build(),
        tool_calls: meter
            .u64_histogram(GEN_AI_INVOKE_AGENT_TOOL_CALLS)
            .with_unit("{tool_call}")
            .build(),
        inference_calls: meter
            .u64_histogram(GEN_AI_INVOKE_AGENT_INFERENCE_CALLS)
            .with_unit("{inference_call}")
            .build(),
        execute_tool_duration: meter.f64_histogram(GEN_AI_EXECUTE_TOOL_DURATION).with_unit("s").build(),
    }
}

#[cfg(test)]
#[path = "telemetry_tests.rs"]
mod tests;
