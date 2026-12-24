#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// How many of a run's tokens its harness billed twice over: once to notice the content at
/// all, and again either to read a cached copy back at a discount or to write a fresh copy
/// into the cache at a premium.
///
/// Absent entirely (`RunMetrics::cached_tokens` is `None`) when the harness never reports
/// cache activity at all. That is a different claim from a harness that checked and cached
/// nothing: collapsing the two would tell a reader chasing cost that every silent harness
/// ran cache-free, when the true answer is that nobody looked. `read_tokens` and
/// `write_tokens` price in opposite directions, so a harness that names only one of them
/// (codex's `cached_input_tokens`, cursor-agent's `cacheReadTokens`) leaves the other side
/// `None` rather than folding it in at 0, which would claim a write count the harness never
/// gave.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct CacheTokens {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) read_tokens: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) write_tokens: Option<u64>,
}

impl CacheTokens {
    /// Refuses a value naming neither side, since that carries no information a caller
    /// could not already read from the whole field being absent.
    pub fn parse(read_tokens: Option<u64>, write_tokens: Option<u64>) -> std::result::Result<Self, String> {
        if read_tokens.is_none() && write_tokens.is_none() {
            return Err(
                "cache tokens must report a read count, a write count, or both: naming neither is the same claim as the field being absent"
                    .to_string(),
            );
        }
        Ok(Self {
            read_tokens,
            write_tokens,
        })
    }

    /// Tokens served from a cached entry, billed at a discount. `None` when this harness
    /// never reports reads, not when it reported reading zero.
    pub fn read_tokens(self) -> Option<u64> {
        self.read_tokens
    }

    /// Tokens spent writing a fresh entry into the cache, billed at a premium. `None` when
    /// this harness never reports writes, not when it reported writing zero.
    pub fn write_tokens(self) -> Option<u64> {
        self.write_tokens
    }
}

impl<'de> Deserialize<'de> for CacheTokens {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = RawCacheTokens::deserialize(deserializer)?;
        Self::parse(raw.read_tokens, raw.write_tokens).map_err(de::Error::custom)
    }
}

/// Written by hand rather than derived because the derived shape admits `{}` and a pair of
/// explicit nulls, which `Deserialize` then refuses. A schema looser than its own parser is
/// worse here than elsewhere: `eval verify --mode strict` would call such an artifact
/// conformant and the next command to read it would fail on the same bytes.
impl JsonSchema for CacheTokens {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "CacheTokens".into()
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "type": "object",
            "description": "How many of a run's tokens its harness billed twice over. Absent entirely when the harness never reports cache activity, which is a different claim from a harness that checked and cached nothing. At least one side must be named: a value naming neither carries no information the field being absent does not already carry.",
            "properties": {
                "read_tokens": {
                    "type": ["integer", "null"],
                    "format": "uint64",
                    "minimum": 0
                },
                "write_tokens": {
                    "type": ["integer", "null"],
                    "format": "uint64",
                    "minimum": 0
                }
            },
            "anyOf": [
                {
                    "required": ["read_tokens"],
                    "properties": { "read_tokens": { "type": "integer" } }
                },
                {
                    "required": ["write_tokens"],
                    "properties": { "write_tokens": { "type": "integer" } }
                }
            ]
        })
    }
}
