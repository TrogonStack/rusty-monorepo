#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Default)]
pub struct TimingFile {
    pub duration_ms: u64,
    pub exit_code: Option<i32>,
    pub total_tokens: Option<u64>,
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub cached_tokens: Option<CacheTokens>,
    /// What this run cost, or why nobody can say. Absent when the harness prices its runs
    /// and did not price this one, which is a different fact from a harness that prices
    /// none of them.
    pub cost: Option<RunCost>,
}

impl Serialize for TimingFile {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        SerializedTimingFile::from(self).serialize(serializer)
    }
}

impl JsonSchema for TimingFile {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "TimingFile".into()
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        SerializedTimingFile::json_schema(generator)
    }
}

impl<'de> Deserialize<'de> for TimingFile {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let declared = DeclaredTimingFile::deserialize(deserializer)?;
        Ok(Self {
            duration_ms: declared.duration_ms,
            exit_code: declared.exit_code,
            total_tokens: declared.total_tokens,
            input_tokens: declared.input_tokens,
            output_tokens: declared.output_tokens,
            cached_tokens: declared.cached_tokens,
            cost: declared
                .cost
                .or_else(|| declared.cost_usd.map(|usd| RunCost::Priced { usd })),
        })
    }
}
