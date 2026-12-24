//! Whether the graders that scored a suite can be trusted, checked against the cases a
//! human actually labelled.
//!
//! A judge vote split (`--grader-votes`) says a judge itself was unsure. It says nothing
//! about the case a judge is unanimous and simply wrong, which only a human label can
//! catch. This joins every scored assertion against the human verdicts recorded in
//! `feedback.json` and reports how often the two agree, per grader and per grader kind,
//! so a grader nobody has checked against a human is visibly unchecked rather than
//! silently assumed correct.

mod constants;
pub use constants::GRADER_AGREEMENT_FILE_NAME;
use std::fmt;
use std::path::Path;
use std::str::FromStr;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use super::feedback::{
    feedback_path_for_run, grading_path_for_run, load_report, AssertionVerdict, HumanVerdict, LoadedReport,
};
use super::grading::telemetry::{phase_span, record_error};
use super::grading::{AssertionGradeResult, GraderKind, GradingFile};
use super::judge_votes::JudgeVoteTally;
use super::proportion::{Interval, Proportion};

#[derive(Error, Debug)]
pub enum GraderAgreementError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("{0}")]
    Message(String),
}

pub type Result<T> = std::result::Result<T, GraderAgreementError>;

impl GraderAgreementError {
    pub(crate) fn error_type(&self) -> &'static str {
        match self {
            Self::Io(_) => "io",
            Self::Json(_) => "json",
            Self::Message(_) => "invalid_report",
        }
    }
}

/// Runs `work` inside `span`, marking it failed when `work` fails.
fn phase<T>(span: tracing::Span, work: impl FnOnce() -> Result<T>) -> Result<T> {
    let result = span.in_scope(work);
    if let Err(error) = &result {
        record_error(&span, error.error_type());
    }
    result
}

impl From<super::feedback::FeedbackError> for GraderAgreementError {
    fn from(value: super::feedback::FeedbackError) -> Self {
        GraderAgreementError::Message(value.to_string())
    }
}

#[path = "grader_agreement_types/__type_1_agreementthreshold.rs"]
mod __type_1_agreementthreshold;
pub use self::__type_1_agreementthreshold::AgreementThreshold;

#[path = "grader_agreement_types/__type_2_agreementbucket.rs"]
mod __type_2_agreementbucket;
pub use self::__type_2_agreementbucket::AgreementBucket;

#[path = "grader_agreement_types/__type_3_agreementbygraderkind.rs"]
mod __type_3_agreementbygraderkind;
pub use self::__type_3_agreementbygraderkind::AgreementByGraderKind;

#[path = "grader_agreement_types/__type_4_disagreement.rs"]
mod __type_4_disagreement;
pub use self::__type_4_disagreement::Disagreement;

#[path = "grader_agreement_types/__type_5_unlabeledassertion.rs"]
mod __type_5_unlabeledassertion;
pub use self::__type_5_unlabeledassertion::UnlabeledAssertion;

#[path = "grader_agreement_types/__type_6_coveragesummary.rs"]
mod __type_6_coveragesummary;
pub use self::__type_6_coveragesummary::CoverageSummary;

#[path = "grader_agreement_types/__type_7_graderagreementdocument.rs"]
mod __type_7_graderagreementdocument;
pub use self::__type_7_graderagreementdocument::GraderAgreementDocument;

/// Joins every run's `grading.json` against its `feedback.json` human labels and builds
/// the full agreement report.
///
/// Only assertions a grader actually scored are considered: an excluded, unsupported, or
/// ungraded result never rendered a pass/fail call, so there is nothing for a human
/// verdict to agree or disagree with.
pub fn build_grader_agreement_document(report_dir: &Path) -> Result<GraderAgreementDocument> {
    let loaded = phase(phase_span!("load report"), || Ok(load_report(report_dir)?))?;
    phase(phase_span!("collect verdicts"), || {
        collect_agreement(report_dir, &loaded)
    })
}

fn collect_agreement(report_dir: &Path, loaded: &LoadedReport) -> Result<GraderAgreementDocument> {
    let mut overall_agreements = 0usize;
    let mut overall_disagreements = 0usize;
    let mut by_kind = AgreementByGraderKind::empty();
    let mut disagreements = Vec::new();
    let mut graded_assertions = 0usize;
    let mut labeled_assertions = 0usize;
    let mut unlabeled = Vec::new();

    for run in &loaded.runs {
        let grading_path = grading_path_for_run(report_dir, &run.paths.workspace);
        if !grading_path.is_file() {
            continue;
        }
        let grading: GradingFile = serde_json::from_str(&std::fs::read_to_string(&grading_path)?)?;

        let assertion_ids = loaded
            .assertion_ids_by_case
            .get(&run.eval_case_id)
            .cloned()
            .unwrap_or_default();

        let feedback_path = feedback_path_for_run(report_dir, &run.paths.workspace);
        let assertion_verdicts = if feedback_path.is_file() {
            let content = std::fs::read_to_string(&feedback_path)?;
            let document: super::feedback::FeedbackDocument = serde_json::from_str(&content)?;
            document.assertion_verdicts
        } else {
            Default::default()
        };

        for (assertion_id, result) in assertion_ids.iter().zip(grading.assertion_results.iter()) {
            if !result.is_scored() {
                continue;
            }
            graded_assertions += 1;

            let Some(verdict) = assertion_verdicts.get(assertion_id) else {
                unlabeled.push(UnlabeledAssertion {
                    run_id: run.id.clone(),
                    assertion_id: assertion_id.clone(),
                    grader_kind: result.grader.kind,
                });
                continue;
            };
            labeled_assertions += 1;

            record_verdict(
                &run.id,
                assertion_id,
                result,
                verdict,
                &mut overall_agreements,
                &mut overall_disagreements,
                &mut by_kind,
                &mut disagreements,
            );
        }
    }

    disagreements.sort_by(|a, b| {
        (a.run_id.as_str(), a.assertion_id.as_str()).cmp(&(b.run_id.as_str(), b.assertion_id.as_str()))
    });
    unlabeled.sort_by(|a, b| {
        (a.run_id.as_str(), a.assertion_id.as_str()).cmp(&(b.run_id.as_str(), b.assertion_id.as_str()))
    });

    Ok(GraderAgreementDocument {
        overall: AgreementBucket::from_counts(overall_agreements, overall_disagreements),
        by_grader_kind: by_kind.finalized(),
        disagreements,
        coverage: CoverageSummary {
            graded_assertions,
            labeled_assertions,
            unlabeled,
        },
    })
}

#[allow(clippy::too_many_arguments)]
fn record_verdict(
    run_id: &str,
    assertion_id: &str,
    result: &AssertionGradeResult,
    verdict: &AssertionVerdict,
    overall_agreements: &mut usize,
    overall_disagreements: &mut usize,
    by_kind: &mut AgreementByGraderKind,
    disagreements: &mut Vec<Disagreement>,
) {
    let agrees = result.passed == verdict.verdict.passed();

    if agrees {
        *overall_agreements += 1;
    } else {
        *overall_disagreements += 1;
    }

    if let Some(bucket) = by_kind.bucket_mut(result.grader.kind) {
        if agrees {
            bucket.agreements += 1;
        } else {
            bucket.disagreements += 1;
        }
    }

    if !agrees {
        disagreements.push(Disagreement {
            run_id: run_id.to_string(),
            assertion_id: assertion_id.to_string(),
            grader_kind: result.grader.kind,
            grader_passed: result.passed,
            grader_evidence: result.evidence.clone(),
            human_verdict: verdict.verdict,
            human_rationale: verdict.rationale.clone(),
            votes: result.votes,
        });
    }
}

/// Recomputes each bucket's rate and interval from its raw counts, since
/// `record_verdict` only accumulates counts and the derived fields are cheaper to
/// recompute once at the end than to keep in sync one increment at a time.
fn finalize_bucket(bucket: AgreementBucket) -> AgreementBucket {
    AgreementBucket::from_counts(bucket.agreements, bucket.disagreements)
}

pub fn write_grader_agreement(report_dir: &Path, document: &GraderAgreementDocument) -> Result<()> {
    phase(phase_span!("write grader agreement"), || {
        let path = report_dir.join(GRADER_AGREEMENT_FILE_NAME);
        std::fs::write(path, serde_json::to_string_pretty(document)?)?;
        Ok(())
    })
}

#[cfg(test)]
#[path = "grader_agreement_tests.rs"]
mod tests;
