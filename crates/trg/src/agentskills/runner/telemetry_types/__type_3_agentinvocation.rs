#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// The `invoke_agent` span around one harness subprocess.
pub(crate) struct AgentInvocation {
    pub(super) runner: Runner,
    pub(super) span: tracing::Span,
}

impl AgentInvocation {
    pub(crate) fn begin(runner: Runner, runner_model: Option<&str>) -> Self {
        let span = tracing::info_span!(
            "invoke_agent",
            "otel.name" = format!("{} {}", gen_ai_operation_name::INVOKE_AGENT, runner.display_name()),
            "otel.kind" = "client",
            "otel.status_code" = Empty,
            { GEN_AI_OPERATION_NAME } = gen_ai_operation_name::INVOKE_AGENT,
            { GEN_AI_PROVIDER_NAME } = runner.gen_ai_provider(),
            { GEN_AI_AGENT_NAME } = runner.display_name(),
            { GEN_AI_REQUEST_MODEL } = runner_model,
            { GEN_AI_RESPONSE_MODEL } = Empty,
            { GEN_AI_USAGE_INPUT_TOKENS } = Empty,
            { GEN_AI_USAGE_OUTPUT_TOKENS } = Empty,
            { GEN_AI_USAGE_CACHE_READ_INPUT_TOKENS } = Empty,
            { GEN_AI_USAGE_CACHE_WRITE_INPUT_TOKENS } = Empty,
            { EVAL_COST_USD } = Empty,
            { EVAL_HARNESS_DURATION_MS } = Empty,
            { EVAL_HARNESS_API_DURATION_MS } = Empty,
            { PROCESS_EXECUTABLE_NAME } = runner.program_name(),
            { PROCESS_PID } = Empty,
            { PROCESS_EXIT_CODE } = Empty,
            { ERROR_TYPE } = Empty,
        );
        Self { runner, span }
    }

    /// Runs the harness inside this span, handing it the span's trace context so a
    /// harness that exports spans of its own nests them here.
    pub(crate) fn capture(
        &self,
        command: &mut std::process::Command,
        timeout: Option<std::time::Duration>,
        caps: RunCaps,
    ) -> Result<CapturedProcess, RunnerError> {
        let result = self.span.in_scope(|| {
            inject_std_command(command);
            capture_capped(command, timeout, CapWatch::of(self.runner, caps))
        });
        if let Err(error) = &result {
            record_error(&self.span, error.failure_type());
        }
        result
    }

    /// Records what the harness reported, rebuilds its turns and tool calls when it
    /// exported none of its own, and ends the span.
    pub(crate) fn finish(
        self,
        captured: &CapturedProcess,
        outcome: &EvalRunOutcome,
        runner_model: Option<&str>,
        traces: HarnessTraces,
    ) {
        let content = ContentCapture::from_env();
        let reconstruction = harness_spans::reconstruct(
            self.runner,
            HarnessStream {
                stdout: &captured.stdout,
                timeline: &captured.stdout_timeline,
                started_at: captured.started_at,
                ended: if captured.cap_reached.is_some() {
                    StreamEnd::CapReached(captured.ended_at)
                } else if captured.timed_out {
                    StreamEnd::TimedOut(captured.ended_at)
                } else {
                    StreamEnd::Exited(captured.ended_at)
                },
            },
            runner_model,
            content,
        );
        let failure = self.record(captured, outcome, &reconstruction);

        let parent = self.span.context();
        if traces == HarnessTraces::Silent && harness_spans::records(&parent) {
            harness_spans::emit(
                &opentelemetry::global::tracer("trg"),
                &parent,
                self.runner.gen_ai_provider(),
                &reconstruction.steps,
            );
        }
        self.record_metrics(captured, runner_model, &reconstruction, failure);
    }

    pub(super) fn record(
        &self,
        captured: &CapturedProcess,
        outcome: &EvalRunOutcome,
        reconstruction: &Reconstruction,
    ) -> Option<FailureType> {
        let span = &self.span;
        span.record(PROCESS_PID, i64::from(captured.pid));
        if let Some(code) = captured.exit_code {
            span.record(PROCESS_EXIT_CODE, code);
        }
        let tokens = &outcome.tokens;
        let cached = tokens.cached_tokens();
        let selected_items = [
            (GEN_AI_USAGE_INPUT_TOKENS, tokens.input_tokens()),
            (GEN_AI_USAGE_OUTPUT_TOKENS, tokens.output_tokens()),
            (
                GEN_AI_USAGE_CACHE_READ_INPUT_TOKENS,
                cached.and_then(|c| c.read_tokens()),
            ),
            (
                GEN_AI_USAGE_CACHE_WRITE_INPUT_TOKENS,
                cached.and_then(|c| c.write_tokens()),
            ),
        ];
        for (key, value) in selected_items {
            if let Some(value) = value {
                span.record(key, i64::try_from(value).unwrap_or(i64::MAX));
            }
        }
        if let Some(RunCost::Priced { usd }) = outcome.cost {
            span.record(EVAL_COST_USD, usd);
        }
        let summary = &reconstruction.summary;
        if let Some(model) = &summary.response_model {
            span.record(GEN_AI_RESPONSE_MODEL, model.as_str());
        }
        if let Some(duration) = summary.duration_ms {
            span.record(EVAL_HARNESS_DURATION_MS, i64::try_from(duration).unwrap_or(i64::MAX));
        }
        if let Some(duration) = summary.api_duration_ms {
            span.record(
                EVAL_HARNESS_API_DURATION_MS,
                i64::try_from(duration).unwrap_or(i64::MAX),
            );
        }

        let failure = match outcome.status {
            RunStatus::Completed => None,
            RunStatus::Timeout => Some(FailureType::Timeout),
            RunStatus::BudgetExhausted => Some(FailureType::BudgetExhausted),
            RunStatus::Failed => Some(FailureType::of_exit(captured.exit_code).unwrap_or(FailureType::HarnessError)),
        };
        if let Some(failure) = failure {
            record_error(span, failure);
        }
        failure
    }

    pub(super) fn record_metrics(
        &self,
        captured: &CapturedProcess,
        runner_model: Option<&str>,
        reconstruction: &Reconstruction,
        failure: Option<FailureType>,
    ) {
        let instruments = instruments();
        let mut attributes = vec![
            KeyValue::new(GEN_AI_OPERATION_NAME, gen_ai_operation_name::INVOKE_AGENT),
            KeyValue::new(GEN_AI_PROVIDER_NAME, self.runner.gen_ai_provider()),
            KeyValue::new(GEN_AI_AGENT_NAME, self.runner.display_name()),
        ];
        if let Some(model) = runner_model {
            attributes.push(KeyValue::new(GEN_AI_REQUEST_MODEL, model.to_string()));
        }
        if let Some(failure) = failure {
            attributes.push(KeyValue::new(ERROR_TYPE, failure.as_str()));
        }
        instruments
            .invoke_agent_duration
            .record(captured.duration_ms as f64 / 1000.0, &attributes);
        instruments
            .tool_calls
            .record(reconstruction.tool_calls() as u64, &attributes);
        instruments
            .inference_calls
            .record(reconstruction.inference_calls() as u64, &attributes);

        let selected_items = reconstruction.steps.iter().filter(|step| step.is_tool());
        for step in selected_items {
            let mut tool_attributes = vec![
                KeyValue::new(GEN_AI_OPERATION_NAME, gen_ai_operation_name::EXECUTE_TOOL),
                KeyValue::new(GEN_AI_PROVIDER_NAME, self.runner.gen_ai_provider()),
            ];
            if let harness_spans::StepKind::Tool { name, .. } = &step.kind {
                tool_attributes.push(KeyValue::new(GEN_AI_TOOL_NAME, name.clone()));
            }
            if let Some(failure) = step.failure {
                tool_attributes.push(KeyValue::new(ERROR_TYPE, failure.as_str()));
            }
            instruments
                .execute_tool_duration
                .record(step.duration_secs(), &tool_attributes);
        }
    }
}
