#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Set when the judge comes from the same model family as a model that produced the runs it
/// grades.
///
/// A judge tends to rate output from its own family more kindly, so a pass recorded this way
/// is weaker evidence than one from an unrelated judge. It is a warning rather than a
/// refusal, since a same-family judge is sometimes the only one available.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct JudgeIndependenceWarning {
    pub family: ModelFamily,
    pub judge_model: String,
    /// Each graded run's model in that family, or `<runner> default` for a run that left the
    /// choice to a harness that only defaults to that family.
    pub runner_models: Vec<String>,
}

impl JudgeIndependenceWarning {
    pub(super) fn assess(judge: &JudgeModel, runner: Option<Runner>, runs: &[RunRecord]) -> Option<Self> {
        let family = ModelFamily::of(judge.as_str())?;
        let runner_models: std::collections::BTreeSet<String> = runs
            .iter()
            .filter(|run| run.started())
            .filter_map(|run| match &run.runner_model {
                Some(model) => (ModelFamily::of(model.as_str()) == Some(family)).then(|| model.to_string()),
                None => runner
                    .filter(|runner| ModelFamily::of_harness_default(*runner) == Some(family))
                    .map(|runner| format!("{} default", runner.display_name())),
            })
            .collect();
        (!runner_models.is_empty()).then(|| Self {
            family,
            judge_model: judge.as_str().to_string(),
            runner_models: runner_models.into_iter().collect(),
        })
    }

    pub fn describe(&self) -> String {
        format!(
            "WARN: judge model '{}' is from the same model family ({}) as the runs it graded ({}); a judge tends to favour its own family, so prefer a --grader-model from another family",
            self.judge_model,
            self.family,
            self.runner_models.join(", ")
        )
    }
}
