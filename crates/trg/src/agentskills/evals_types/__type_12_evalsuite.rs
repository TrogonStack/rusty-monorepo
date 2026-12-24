#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EvalSuite {
    pub skill_name: NonEmptyString,
    /// The suite author's own claim about which directory this manifest was found in.
    ///
    /// Optional, and checked rather than trusted: a suite is located by the eval
    /// directory `trg` was already told to use (`--eval-dir`, or the default), never by
    /// this field, so it exists to catch the manifest and the caller disagreeing about
    /// where the suite lives rather than to redirect discovery. See
    /// `case_directories::resolve_eval_suite`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eval_dir: Option<EvalDirName>,
    #[serde(deserialize_with = "deserialize_evals")]
    pub evals: Vec<EvalCase>,
}
