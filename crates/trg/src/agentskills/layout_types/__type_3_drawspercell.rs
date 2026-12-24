#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// How many draws each (case, scenario) cell of a report actually took.
///
/// Read back from the runs rather than taken from the operator's `--attempts`, because a
/// case can pin its own count. Keyed on the cell and not on the pass, so a case drawn once
/// still lands in an unsuffixed scenario directory even when another case in the same pass
/// was drawn five times.
pub struct DrawsPerCell(pub(super) HashMap<(String, ScenarioKind), u32>);

impl DrawsPerCell {
    pub fn of(runs: &[RunRecord]) -> Self {
        let mut draws: HashMap<(String, ScenarioKind), u32> = HashMap::new();
        for run in runs {
            let cell = (run.eval_case_id.clone(), run.scenario_id);
            let highest = draws.entry(cell).or_insert(run.attempt);
            *highest = (*highest).max(run.attempt);
        }
        Self(draws)
    }

    pub fn of_run(&self, run: &RunRecord) -> u32 {
        self.0
            .get(&(run.eval_case_id.clone(), run.scenario_id))
            .copied()
            .unwrap_or(1)
    }
}
