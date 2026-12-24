#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct SuiteSection {
    pub skill_name: String,
    pub skill_path: String,
    pub skill_hash: String,
    pub evals_path: String,
    pub evals_hash: String,
    /// The directory the suite was actually resolved from. Recorded so a later reader
    /// (grading, next-iteration) can find the same suite this run did without a flag of
    /// its own; absent on a report written before this field existed, in which case it
    /// means the default.
    #[serde(default)]
    pub eval_dir: EvalDirName,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub old_skill_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub old_skill_hash: Option<String>,
    /// Absent when the run covered every case the suite declares.
    ///
    /// `evals_hash` covers the whole file either way, so without this a narrowed run and a
    /// full one are indistinguishable to a reader comparing two reports.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub case_selection: Option<CaseSelectionRecord>,
}
