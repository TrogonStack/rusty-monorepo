#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// What a completed run has to match to be served to a run that asked for any completed
/// one.
///
/// `--reuse-completed` deliberately forgets the model config, the runner, and the version
/// of it a run was produced with, because an operator iterating on a skill wants each case
/// answered once. It cannot forget the scenario, and it cannot forget which draw of the
/// cell it is looking at. Two arms of the same case differ in nothing else, so serving one
/// arm's run to the other compares a run against itself and reports a delta of zero for a
/// skill that was never exercised; two attempts of one arm differ in nothing at all, and
/// the point of asking for a second one is to get a second sample rather than a copy.
///
/// It cannot forget the scaffold either, for the same reason it cannot forget the fixtures:
/// both decide what was in the directory the run worked in, and a run answers only for the
/// directory it was handed. Nor the companion skills, which are in that directory too and
/// are the very thing an unannounced case asks the run to choose between.
///
/// Nor the tool grant, for the same reason again. What a run could reach decides what it
/// could do, so serving a run made under one grant to a request made under another answers
/// a question nobody asked, and does it invisibly: the report would attribute the reused
/// run the grant of the request rather than the grant it actually ran with.
///
/// Nor the run caps. A run that made forty tool calls under no cap completed; the same run
/// under a cap of five would have been stopped and recorded as `budget_exhausted`, which
/// is the very outcome the cap was asked for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReuseKeyInput {
    pub eval_case_id: String,
    pub skill_hash: String,
    pub evals_hash: String,
    pub fixture_hash: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mock_hash: Option<String>,
    pub scenario: ScenarioKind,
    pub attempt: u32,
    #[serde(default)]
    pub scaffold_hash: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub companion_hash: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_grant: Option<ToolGrant>,
    #[serde(default, skip_serializing_if = "RunCaps::is_unbounded")]
    pub caps: RunCaps,
}

impl ReuseKeyInput {
    pub fn of(key_input: &CacheKeyInput) -> Self {
        Self {
            eval_case_id: key_input.eval_case_id.clone(),
            skill_hash: key_input.skill_hash.clone(),
            evals_hash: key_input.evals_hash.clone(),
            mock_hash: key_input.mock_hash.clone(),
            fixture_hash: key_input.fixture_hash.clone(),
            scenario: key_input.scenario,
            attempt: key_input.attempt,
            scaffold_hash: key_input.scaffold_hash.clone(),
            companion_hash: key_input.companion_hash.clone(),
            tool_grant: key_input.tool_grant.clone(),
            caps: key_input.caps,
        }
    }

    /// The directory this run's reuse pointer lives in.
    ///
    /// One slot per case, scenario and attempt. A single slot per case would let each arm
    /// evict the other's pointer, so a comparison would re-execute every run it was told
    /// to reuse.
    pub(super) fn slot(&self, out_dir: &Path) -> PathBuf {
        cache_root(out_dir)
            .join(REUSE_DIR)
            .join(sanitize_dir_name(&self.eval_case_id))
            .join(self.scenario.as_str())
            .join(format!("attempt-{}", self.attempt))
    }
}
