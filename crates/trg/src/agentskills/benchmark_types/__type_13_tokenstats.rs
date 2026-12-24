#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Default)]
pub struct TokenStats {
    pub total: Option<u64>,
    pub input: Option<u64>,
    pub output: Option<u64>,
    pub cost: Option<BucketCost>,
}

impl Serialize for TokenStats {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        SerializedTokenStats::from(self).serialize(serializer)
    }
}

impl JsonSchema for TokenStats {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "TokenStats".into()
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        SerializedTokenStats::json_schema(generator)
    }
}
