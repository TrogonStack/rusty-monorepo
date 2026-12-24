#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// One `gen_ai.evaluation.result` event.
pub(crate) struct Evaluation<'a> {
    pub name: &'a str,
    pub label: Option<&'a str>,
    pub score: Option<f64>,
    pub explanation: Option<&'a str>,
    pub grader_kind: Option<&'a str>,
    pub case_id: &'a str,
    pub run_id: Option<&'a str>,
    pub provenance: Provenance,
}

impl<'a> Evaluation<'a> {
    /// `name` is the declared grader name when there is one, its kind otherwise.
    pub(crate) fn of_assertion(
        result: &'a AssertionGradeResult,
        name: &'a str,
        grader_kind: &'a str,
        case_id: &'a str,
        run_id: &'a str,
    ) -> Self {
        let label = EvaluationLabel::of(result);
        let score = match (label, result.votes) {
            (EvaluationLabel::Pass | EvaluationLabel::Fail, Some(votes)) if votes.total() > 0 => {
                Some(f64::from(votes.passed) / f64::from(votes.total()))
            }
            (EvaluationLabel::Pass, _) => Some(1.0),
            (EvaluationLabel::Fail, _) => Some(0.0),
            _ => None,
        };
        Self {
            name,
            label: Some(label.as_str()),
            score,
            explanation: Some(result.evidence.as_str()),
            grader_kind: Some(grader_kind),
            case_id,
            run_id: Some(run_id),
            provenance: Provenance::Live,
        }
    }

    /// Emits the event through the logs bridge in the context of `parent` when
    /// the report recorded one, so it lands in the run's trace even though that
    /// run span ended in an earlier pass, and in the current span's otherwise.
    /// The explanation quotes what was graded, so it is content, and the event goes
    /// to the logs signal alone: as a span event it would put that content on a trace
    /// whatever the capture mode allows there.
    pub(crate) fn emit(&self, parent: Option<&SpanReference>, content: ContentCapture) {
        let explanation = self.explanation.filter(|_| content.includes_event());
        let _context = parent.map(|reference| {
            opentelemetry::Context::current()
                .with_remote_span_context(reference.span_context())
                .attach()
        });
        tracing::event!(
            name: "gen_ai.evaluation.result",
            target: LOGS_ONLY_TARGET,
            tracing::Level::INFO,
            { GEN_AI_EVALUATION_NAME } = self.name,
            { GEN_AI_EVALUATION_SCORE_VALUE } = self.score,
            { GEN_AI_EVALUATION_SCORE_LABEL } = self.label,
            { GEN_AI_EVALUATION_EXPLANATION } = explanation,
            { EVAL_GRADER_KIND } = self.grader_kind,
            { EVAL_CASE_ID } = self.case_id,
            { EVAL_RUN_ID } = self.run_id,
            { EVAL_REPLAYED } = self.provenance.replayed()
        );
    }
}
