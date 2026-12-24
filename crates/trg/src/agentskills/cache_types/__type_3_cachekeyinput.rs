#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CacheKeyInput {
    pub eval_case_id: String,
    pub skill_hash: String,
    pub evals_hash: String,
    pub fixture_hash: String,
    /// The resolved mock set's content hash, for a case that declares mcp mocks.
    ///
    /// `evals_hash` only covers mock content by accident, and only for a suite authored
    /// as case directories: `canonical_directory_hash` walks every file under a case
    /// directory, mocks included, but a manifest-authored suite's hash is the manifest
    /// bytes alone, and suite-level mocks under `evals/mocks/` sit outside any case
    /// directory either way. `None` for a case with no mocks rather than the empty
    /// set's hash, mirroring `scaffold_hash`: a case that declares none must serialize
    /// exactly as it did before this field existed, or every entry already on disk is
    /// evicted for nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mock_hash: Option<String>,
    pub model_config: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub runner_model: Option<String>,
    pub runner_kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub runner_version: Option<String>,
    pub scenario: ScenarioKind,
    /// Which draw of this cell the run is.
    ///
    /// `--attempts` asks for the same cell more than once precisely because one run of a
    /// non-deterministic agent says little about it. Without this the second draw is
    /// served the first one's artifacts, and the spread the benchmark reports across
    /// attempts is zero by construction rather than by measurement.
    pub attempt: u32,
    pub prompt_contract_version: String,
    /// What the run was allowed to see of this machine and of the live skill tree.
    ///
    /// Both decide what the harness could read while it worked, so a completed run
    /// answers only for the pair it ran under. Serving it to another pair would
    /// report a policy the run never ran with.
    #[serde(default)]
    pub environment: EnvironmentPolicy,
    /// What the run's harness was allowed to do without being asked.
    ///
    /// A grant decides what the harness could actually carry out, so a run answers only
    /// for the grant it ran under. Serving a workspace-write run to an invocation that
    /// asked for an unrestricted one would report a grant the run never had, which is the
    /// reproducibility the grant exists to provide reported away by the cache.
    #[serde(default)]
    pub permission: PermissionGrant,
    /// The tool grant the run's harness was actually given, once the operator's
    /// ceiling and the case's own declaration are combined.
    ///
    /// A different grant can permit a different set of tool calls, so a run answers
    /// only for the grant it ran under; serving it to a request under another grant
    /// would report tool access the run never had.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_grant: Option<ToolGrant>,
    #[serde(default)]
    pub skill_staging: SkillStaging,
    /// What the case's workspace scaffold said, for a case that declares one.
    ///
    /// The script decides the directory the run worked in, and `skill_hash` is the digest of
    /// `SKILL.md` alone, so nothing else here would notice the script being edited. A case
    /// that declares no scaffold serializes as it always did, which leaves entries written
    /// before this field readable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scaffold_hash: Option<String>,
    /// What the case's companion skills held, for a case that declares any.
    ///
    /// The distractors decide what the run had to choose between, and nothing else here
    /// notices one of them changing: `evals_hash` covers the bytes that name the path and
    /// `skill_hash` is the digest of the skill under test. A case that declares none
    /// serializes as it always did, which leaves entries written before this field readable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub companion_hash: Option<String>,
    /// What the run was allowed to spend in tool calls and turns.
    ///
    /// A cap decides whether a run was stopped as `budget_exhausted` or allowed to
    /// finish, so a run answers only for the caps it ran under. An unbounded run
    /// serializes as it did before this field existed, which keeps entries already on
    /// disk readable.
    #[serde(default, skip_serializing_if = "RunCaps::is_unbounded")]
    pub caps: RunCaps,
}
