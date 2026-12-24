#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Token counts one model turn reported, each `None` when the harness left it out.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TurnUsage {
    pub input: Option<u64>,
    pub output: Option<u64>,
    pub cache_read: Option<u64>,
    pub cache_write: Option<u64>,
}

impl TurnUsage {
    pub(super) fn read(block: Option<&Value>, names: [&str; 4]) -> Self {
        let count = |name: &str| block.and_then(|block| block.get(name)).and_then(Value::as_u64);
        Self {
            input: count(names[0]),
            output: count(names[1]),
            cache_read: count(names[2]),
            cache_write: count(names[3]),
        }
    }

    /// Every input token the call sent, cached or not; `None` when none were reported.
    pub(super) fn sent(self) -> Option<u64> {
        [self.input, self.cache_read, self.cache_write]
            .into_iter()
            .flatten()
            .reduce(u64::saturating_add)
    }

    pub(super) fn attributes(self) -> impl Iterator<Item = KeyValue> {
        [
            (GEN_AI_USAGE_INPUT_TOKENS, self.input),
            (GEN_AI_USAGE_OUTPUT_TOKENS, self.output),
            (GEN_AI_USAGE_CACHE_READ_INPUT_TOKENS, self.cache_read),
            (GEN_AI_USAGE_CACHE_WRITE_INPUT_TOKENS, self.cache_write),
        ]
        .into_iter()
        .filter_map(|(key, value)| value.map(|value| KeyValue::new(key, i64::try_from(value).unwrap_or(i64::MAX))))
    }
}
