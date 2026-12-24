//! What a run's transcript says about how the harness spent its turns and tool calls.
//!
//! A run's token total says a run was expensive, not why. A single tool result large
//! enough to fill a turn, or a search the harness kept repeating after another tool had
//! already answered, only shows up once each tool is counted on its own.

use std::collections::{BTreeMap, HashSet};
use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// How many model turns a run took, as its harness's stream reports them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct TurnCount(u64);

impl TurnCount {
    pub fn new(turns: u64) -> Self {
        Self(turns)
    }

    pub fn get(self) -> u64 {
        self.0
    }
}

impl fmt::Display for TurnCount {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

#[path = "transcript_metrics_types/__type_1_toolcallcount.rs"]
mod __type_1_toolcallcount;
pub use self::__type_1_toolcallcount::ToolCallCount;

#[path = "transcript_metrics_types/__type_2_resultbytes.rs"]
mod __type_2_resultbytes;
pub use self::__type_2_resultbytes::ResultBytes;

#[path = "transcript_metrics_types/__type_3_runcount.rs"]
mod __type_3_runcount;
pub use self::__type_3_runcount::RunCount;

#[path = "transcript_metrics_types/__type_4_observedtoolcall.rs"]
mod __type_4_observedtoolcall;
pub use self::__type_4_observedtoolcall::ObservedToolCall;

#[path = "transcript_metrics_types/__type_5_toolusage.rs"]
mod __type_5_toolusage;
pub use self::__type_5_toolusage::ToolUsage;

#[path = "transcript_metrics_types/__type_6_transcriptmetrics.rs"]
mod __type_6_transcriptmetrics;
pub use self::__type_6_transcriptmetrics::TranscriptMetrics;

#[path = "transcript_metrics_types/__type_7_tooltally.rs"]
mod __type_7_tooltally;
pub use self::__type_7_tooltally::ToolTally;

/// Every tool any of `runs` called, ordered by tool name.
pub fn tally_tools<'a>(runs: impl IntoIterator<Item = &'a TranscriptMetrics>) -> Vec<ToolTally> {
    let mut tallies: BTreeMap<&str, ToolTally> = BTreeMap::new();
    for run in runs {
        for usage in &run.tools {
            let tally = tallies.entry(usage.tool.as_str()).or_insert_with(|| ToolTally {
                tool: usage.tool.clone(),
                runs: RunCount::default(),
                calls: ToolCallCount::default(),
                repeated_calls: ToolCallCount::default(),
                largest_result_bytes: None,
            });
            tally.runs.increment();
            tally.calls = tally.calls + usage.calls;
            tally.repeated_calls = tally.repeated_calls + usage.repeated_calls;
            tally.largest_result_bytes = tally.largest_result_bytes.max(usage.largest_result_bytes);
        }
    }
    tallies.into_values().collect()
}

#[cfg(test)]
#[path = "transcript_metrics_tests.rs"]
mod tests;
