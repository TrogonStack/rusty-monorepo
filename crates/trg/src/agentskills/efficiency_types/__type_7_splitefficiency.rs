#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// One split's efficiency verdicts. `tokens` reads total tokens per run.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SplitEfficiency {
    pub cost: CostVerdict,
    pub duration: DurationVerdict,
    pub tokens: TokenVerdict,
}

impl SplitEfficiency {
    pub fn regressed(&self, metric: EfficiencyMetric) -> bool {
        match metric {
            EfficiencyMetric::Cost => matches!(self.cost, CostVerdict::Costlier(_)),
            EfficiencyMetric::Duration => matches!(self.duration, DurationVerdict::Slower(_)),
            EfficiencyMetric::Tokens => matches!(self.tokens, TokenVerdict::MoreTokens(_)),
        }
    }
}
