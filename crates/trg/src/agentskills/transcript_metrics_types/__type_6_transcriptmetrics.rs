#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Turn and tool counts read off one run's transcript.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TranscriptMetrics {
    pub turns: TurnCount,
    pub tool_calls: ToolCallCount,
    /// Calls with the same tool and arguments as an earlier call in the same run.
    pub repeated_tool_calls: ToolCallCount,
    /// The most input tokens any single turn sent, cache reads and writes included.
    /// Absent for a harness that reports usage only for the whole run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peak_turn_input_tokens: Option<u64>,
    /// Ordered by tool name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tools: Vec<ToolUsage>,
}

impl TranscriptMetrics {
    pub fn measure<'a>(
        turns: TurnCount,
        peak_turn_input_tokens: Option<u64>,
        calls: impl IntoIterator<Item = ObservedToolCall<'a>>,
    ) -> Self {
        let mut tools: BTreeMap<&str, ToolUsage> = BTreeMap::new();
        let mut seen: HashSet<(&str, &str)> = HashSet::new();
        let mut tool_calls = ToolCallCount::default();
        let mut repeated_tool_calls = ToolCallCount::default();
        for call in calls {
            tool_calls.increment();
            let usage = tools.entry(call.tool).or_insert_with(|| ToolUsage {
                tool: call.tool.to_string(),
                calls: ToolCallCount::default(),
                repeated_calls: ToolCallCount::default(),
                largest_result_bytes: None,
            });
            usage.calls.increment();
            if let Some(arguments) = call.arguments {
                if !seen.insert((call.tool, arguments)) {
                    usage.repeated_calls.increment();
                    repeated_tool_calls.increment();
                }
            }
            if let Some(result) = call.result {
                let bytes = ResultBytes::new(u64::try_from(result.len()).unwrap_or(u64::MAX));
                usage.largest_result_bytes = usage.largest_result_bytes.max(Some(bytes));
            }
        }
        Self {
            turns,
            tool_calls,
            repeated_tool_calls,
            peak_turn_input_tokens,
            tools: tools.into_values().collect(),
        }
    }
}
