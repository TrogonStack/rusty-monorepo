#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// What the bundle says about the suite's `test`-split cases, instead of showing them.
///
/// A missing field would read as an oversight; a variant that names the empty case as
/// explicitly as the populated one is what lets the markdown nudge toward declaring test
/// cases rather than silently omitting a section.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, JsonSchema)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum HeldOutSection {
    /// The suite declares no `test`-split cases, so nothing was withheld from this bundle.
    NoTestCases,
    /// The suite declares `test`-split cases, but this run's selection (`--split train`,
    /// `--case`) did not cover any of them, so there is nothing to aggregate. Distinct from
    /// [`Self::NoTestCases`]: the suite is not missing a held-out set, this run just did not
    /// exercise it.
    DeclaredNotRun { declared_test_case_count: usize },
    Withheld {
        test_case_count: usize,
        test_run_count: usize,
        scenarios: BTreeMap<String, HeldOutScenarioStats>,
        deltas: HeldOutDeltas,
    },
}
