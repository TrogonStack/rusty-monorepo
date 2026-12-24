#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Every tool one scenario's runs called, so a tool whose results flood a turn or whose
/// calls keep repeating stands out from the run totals it is buried in.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, JsonSchema)]
pub struct ScenarioToolUsage {
    pub scenario: ScenarioKind,
    /// Runs whose transcripts were measured.
    pub measured_runs: RunCount,
    pub tools: Vec<ToolTally>,
}
