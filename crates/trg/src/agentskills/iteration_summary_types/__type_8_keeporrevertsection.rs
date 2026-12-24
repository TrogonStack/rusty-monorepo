#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, JsonSchema)]
pub struct KeepOrRevertSection {
    pub suites: SuiteComparison,
    /// Empty when `suites` is `different_suites`, since a verdict across two different
    /// suites is not a verdict about the change.
    pub by_split: BTreeMap<EvalSplit, SplitVerdict>,
    pub recommendation: Recommendation,
    /// Set when the test split's `with_skill` arm has no headroom left, so `recommendation`
    /// is not misread as an ordinary `inconclusive` or a clean `keep`: the split it depends
    /// on most could not have shown `improved` here no matter what the change did.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capped_by_saturation: Option<SaturationCap>,
    /// Whether this iteration's `with_skill` runs cost more, ran longer or spent more
    /// tokens than the previous iteration's. Kept apart from `recommendation`, which reads
    /// pass rates only. Absent from a document written before these verdicts existed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub efficiency: Option<EfficiencySection>,
}
