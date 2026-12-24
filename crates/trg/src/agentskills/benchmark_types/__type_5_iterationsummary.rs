#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct IterationSummary {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub always_pass: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub always_fail: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub helped_by_skill: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub flaky_assertions: Vec<FlakyAssertionRecord>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub timing_outliers: Vec<MetricOutlier>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub token_outliers: Vec<MetricOutlier>,
}
