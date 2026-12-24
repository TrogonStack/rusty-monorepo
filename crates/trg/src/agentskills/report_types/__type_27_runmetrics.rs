#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Default)]
pub struct RunMetrics {
    pub duration_ms: Option<u64>,
    pub exit_code: Option<i32>,
    /// The tokens every harness agrees to count the same way: input plus output, never a
    /// cached count folded in. See `cached_tokens` for what each harness billed again.
    pub total_tokens: Option<u64>,
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub cached_tokens: Option<CacheTokens>,
    /// What this run cost, or why nobody can say.
    ///
    /// A bare number here could not tell a harness that prices nothing from a harness
    /// that priced everything but this run, so a reader totalling a mixed history counted
    /// the first as a run that cost nothing.
    pub cost: Option<RunCost>,
    /// Turn and per-tool counts read off the run's transcript; absent for a run that
    /// left no transcript, and for every run recorded before these were measured.
    pub transcript: Option<TranscriptMetrics>,
}

impl Serialize for RunMetrics {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        SerializedRunMetrics::from(self).serialize(serializer)
    }
}

impl JsonSchema for RunMetrics {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "RunMetrics".into()
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        SerializedRunMetrics::json_schema(generator)
    }
}

impl<'de> Deserialize<'de> for RunMetrics {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let declared = DeclaredRunMetrics::deserialize(deserializer)?;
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
            transcript: declared.transcript,
        })
    }
}
