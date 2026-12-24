#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// The run statuses behind an assertion tally.
///
/// An assertion tally alone cannot separate a skill that failed its checks from
/// a runner that never produced a workspace to check, and both arrive as
/// `0/N passed`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GradedRunStatuses {
    pub completed: usize,
    pub failed: usize,
    pub timed_out: usize,
    /// Runs stopped for going past a cap on their tool calls or turns. Absent from
    /// grading files written before runs could be capped.
    #[serde(default)]
    pub budget_exhausted: usize,
    pub skipped: usize,
    pub unrecognized: usize,
}

impl GradedRunStatuses {
    pub fn record(&mut self, status: &str) {
        match status {
            "completed" => self.completed += 1,
            "failed" => self.failed += 1,
            "timeout" => self.timed_out += 1,
            "budget_exhausted" => self.budget_exhausted += 1,
            "skipped" => self.skipped += 1,
            _ => self.unrecognized += 1,
        }
    }

    pub fn not_completed(self) -> usize {
        self.failed + self.timed_out + self.budget_exhausted + self.skipped + self.unrecognized
    }

    pub fn describe_not_completed(self) -> Option<String> {
        let parts: Vec<String> = [
            (self.failed, "failed"),
            (self.timed_out, "timed out"),
            (self.budget_exhausted, "stopped at a run cap"),
            (self.skipped, "skipped"),
            (self.unrecognized, "of an unrecognized status"),
        ]
        .into_iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, label)| format!("{count} {label}"))
        .collect();

        if parts.is_empty() {
            None
        } else {
            Some(parts.join(", "))
        }
    }
}
