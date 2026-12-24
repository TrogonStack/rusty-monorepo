#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// The single place the grading arithmetic lives, so the writer and both
/// validators cannot drift from one another.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GradingCounts {
    pub passed: usize,
    pub failed: usize,
    pub unsupported: usize,
    pub excluded: usize,
    pub ungraded: usize,
    pub total: usize,
}

impl GradingCounts {
    pub fn tally(results: &[AssertionGradeResult]) -> Self {
        let mut passed = 0;
        let mut unsupported = 0;
        let mut excluded = 0;
        let mut ungraded = 0;
        for result in results {
            match result.outcome() {
                AssertionOutcome::Excluded => excluded += 1,
                AssertionOutcome::Unsupported => unsupported += 1,
                AssertionOutcome::Ungraded => ungraded += 1,
                AssertionOutcome::Scored if result.passed => passed += 1,
                AssertionOutcome::Scored => {}
            }
        }
        let total = results.len();
        Self {
            passed,
            failed: total - passed - unsupported - excluded - ungraded,
            unsupported,
            excluded,
            ungraded,
            total,
        }
    }

    pub fn scored(self) -> usize {
        self.total - self.unsupported - self.excluded - self.ungraded
    }

    pub fn pass_rate(self) -> Option<f64> {
        if self.scored() == 0 {
            None
        } else {
            Some(self.passed as f64 / self.scored() as f64)
        }
    }

    pub fn summary(self) -> GradingSummary {
        GradingSummary {
            passed: self.passed,
            failed: self.failed,
            total: self.total,
            unsupported: self.unsupported,
            excluded: self.excluded,
            ungraded: self.ungraded,
            pass_rate: self.pass_rate(),
        }
    }
}
