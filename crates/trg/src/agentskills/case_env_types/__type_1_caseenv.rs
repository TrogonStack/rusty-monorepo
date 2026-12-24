#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// The variables one case adds to its own run.
///
/// Ordered rather than hashed so two passes over the same suite hand the harness the same
/// environment and hash to the same cache key.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct CaseEnv(pub(super) BTreeMap<CaseEnvKey, String>);

impl CaseEnv {
    pub fn parse<K, V>(entries: impl IntoIterator<Item = (K, V)>) -> Result<Self, String>
    where
        K: Into<String>,
        V: Into<String>,
    {
        let mut vars = BTreeMap::new();
        for (name, value) in entries {
            let key = CaseEnvKey::parse(name)?;
            let value = value.into();
            if value.contains('\0') {
                return Err(format!(
                    "the value of {key} holds a NUL byte, which no process can be handed: the run would fail to start rather than answer the case"
                ));
            }
            vars.insert(key, value);
        }
        Ok(Self(vars))
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.0.iter().map(|(key, value)| (key.as_str(), value.as_str()))
    }
}

impl<'de> Deserialize<'de> for CaseEnv {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let raw = BTreeMap::<String, String>::deserialize(deserializer)?;
        Self::parse(raw).map_err(serde::de::Error::custom)
    }
}

impl JsonSchema for CaseEnv {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "CaseEnv".into()
    }

    /// Written by hand rather than derived, and kept as strict as `Deserialize`, because a
    /// schema looser than its own parser lets `eval verify --mode strict` call a suite
    /// conformant that `eval run` then refuses to read.
    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "description": "Variables this case adds to its own run's environment. Names are confined to EVAL_* so a case cannot rewrite the environment the policy promised.",
            "type": "object",
            "propertyNames": { "pattern": "^EVAL_[A-Z0-9_]+$" },
            "additionalProperties": { "type": "string" }
        })
    }
}
