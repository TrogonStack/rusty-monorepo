#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// `delta` is a subtraction between two pass rates, each already a ratio over its own
/// arm's attempts. Nothing about `with_skill_pass_rate` or `without_skill_pass_rate`
/// says whether that ratio was drawn from three attempts or thirty, so the attempt
/// counts ride alongside it rather than being left for a reader to assume.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct HelpedBySkillRecord {
    pub eval_case_id: String,
    pub assertion: String,
    pub with_skill_pass_rate: f64,
    pub without_skill_pass_rate: f64,
    pub delta: f64,
    pub with_skill_attempts: u32,
    pub without_skill_attempts: u32,
}
