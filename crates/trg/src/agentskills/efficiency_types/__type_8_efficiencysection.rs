#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct EfficiencySection {
    pub tolerances: EfficiencyTolerances,
    /// Empty when the suites differ, for the same reason the pass-rate verdicts are.
    pub by_split: BTreeMap<EvalSplit, SplitEfficiency>,
}

impl EfficiencySection {
    /// The splits on which `metric` regressed. Each split is its own comparison, so a gate
    /// that fires on any of them is the stricter reading, and the tolerances are what an
    /// operator loosens when that is too strict.
    pub fn regressed_splits(&self, metric: EfficiencyMetric) -> Vec<EvalSplit> {
        self.by_split
            .iter()
            .filter(|(_, verdicts)| verdicts.regressed(metric))
            .map(|(split, _)| *split)
            .collect()
    }
}
