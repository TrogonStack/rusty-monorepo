#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Every reading one arm's runs reported, kept per run so the published totals and the
/// per-run shifts between two arms are read from the same values.
#[derive(Debug, Clone, Default)]
pub struct ArmTiming {
    pub(super) runs: usize,
    pub(super) missing_timing: usize,
    pub(super) duration_ms: Vec<u64>,
    pub(super) input_tokens: Vec<u64>,
    pub(super) output_tokens: Vec<u64>,
    pub(super) total_tokens: Vec<u64>,
    pub(super) costs: Vec<RunCost>,
}

impl ArmTiming {
    pub(crate) fn record_run(&mut self, timing: Option<&TimingFileInput>) {
        self.runs += 1;
        let Some(timing) = timing else {
            self.missing_timing += 1;
            return;
        };
        self.duration_ms.extend(timing.duration_ms);
        self.input_tokens.extend(timing.input_tokens);
        self.output_tokens.extend(timing.output_tokens);
        self.total_tokens.extend(timing.total_tokens);
        self.costs.extend(timing.cost());
    }

    /// Runs that belong to the arm but whose timing is never read, such as a failure
    /// scored as zero: they still count against a whole-arm cost.
    pub(crate) fn count_unread_runs(&mut self, count: usize) {
        self.runs += count;
    }

    pub fn runs(&self) -> usize {
        self.runs
    }

    pub fn missing_timing(&self) -> usize {
        self.missing_timing
    }

    pub fn duration_stats(&self) -> DurationStats {
        duration_stats(&self.duration_ms)
    }

    pub fn token_stats(&self) -> TokenStats {
        TokenStats {
            total: sum(&self.total_tokens),
            input: sum(&self.input_tokens),
            output: sum(&self.output_tokens),
            cost: self.cost(),
        }
    }

    pub fn cost(&self) -> Option<BucketCost> {
        bucket_cost(&self.costs, self.runs)
    }

    /// Only a total that covers every run is the arm's cost; a difference against any
    /// other subtracts two different questions from each other.
    pub fn whole_cost_usd(&self) -> Option<f64> {
        self.cost()?.whole_bucket_usd()
    }

    pub fn per_run_duration_ms(&self) -> Vec<f64> {
        as_readings(&self.duration_ms)
    }

    pub fn per_run_input_tokens(&self) -> Vec<f64> {
        as_readings(&self.input_tokens)
    }

    pub fn per_run_total_tokens(&self) -> Vec<f64> {
        as_readings(&self.total_tokens)
    }

    /// Nothing unless every run was priced: the priced runs alone would read the rest as
    /// runs that cost nothing.
    pub fn per_run_cost_usd(&self) -> Option<Vec<f64>> {
        self.whole_cost_usd()?;
        Some(self.costs.iter().filter_map(RunCost::usd).collect())
    }
}
