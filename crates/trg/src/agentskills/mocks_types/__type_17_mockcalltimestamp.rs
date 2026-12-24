#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// The instant a mock server received a call, serialized as RFC 3339 in UTC.
#[derive(Debug, Clone, Copy, PartialEq, Eq, JsonSchema)]
#[schemars(with = "String", extend("format" = "date-time"))]
pub struct MockCallTimestamp(pub(super) chrono::DateTime<chrono::Utc>);

impl MockCallTimestamp {
    pub fn now() -> Self {
        Self(chrono::SubsecRound::trunc_subsecs(chrono::Utc::now(), 6))
    }

    pub fn as_datetime(&self) -> chrono::DateTime<chrono::Utc> {
        self.0
    }
}

impl Serialize for MockCallTimestamp {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(&self.0.to_rfc3339_opts(chrono::SecondsFormat::Micros, true))
    }
}

impl<'de> Deserialize<'de> for MockCallTimestamp {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        chrono::DateTime::parse_from_rfc3339(&raw)
            .map(|at| Self(at.with_timezone(&chrono::Utc)))
            .map_err(serde::de::Error::custom)
    }
}
