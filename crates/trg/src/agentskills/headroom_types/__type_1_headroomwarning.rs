#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// A with_skill arm that has used up its room to show improvement.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct HeadroomWarning {
    /// The Wilson lower bound that met or crossed `threshold`.
    pub lower_bound: f64,
    pub threshold: HeadroomThreshold,
    /// Cases whose with_skill attempts passed every scored assertion across every draw.
    ///
    /// Named by id rather than counted, because `benchmark.json` and
    /// `iteration-summary.json` are the author's own measurement surfaces and already
    /// list every case id elsewhere in the same document; only the improvement bundle
    /// withholds test-split ids from a wider audience.
    pub saturated_case_ids: Vec<String>,
}
