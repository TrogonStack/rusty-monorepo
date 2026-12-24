#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// One `[secrets.vars.<name>]` table as the file spelled it.
///
/// Exactly the secret shapes a var can take: one address, or one address with
/// `fallbacks`. A literal or an env var is not a secret and has no place here.
#[derive(Clone, Debug)]
pub enum NamedSecretConfig {
    WithFallbacks(Box<WithFallbacks<RawSecretVar>>),
    Secret(RawSecretVar),
}

/// Chosen by whether `fallbacks` is written, so a table that is shaped wrongly
/// is reported as that table's own mistake rather than as "no variant matched".
impl<'de> Deserialize<'de> for NamedSecretConfig {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match toml::Value::deserialize(deserializer)? {
            toml::Value::Table(table) if table.contains_key("fallbacks") => {
                from_toml_value(toml::Value::Table(table)).map(|chain| Self::WithFallbacks(Box::new(chain)))
            }
            toml::Value::Table(table) if table.contains_key("backend") => {
                from_toml_value(toml::Value::Table(table)).map(Self::Secret)
            }
            other => Err(serde::de::Error::custom(format!(
                "invalid {}, expected a secret table such as `{{ backend = \"<name>\", path = \"<path>\", key = \"<key>\" }}`, \
                 `{{ backend = \"<name>\", ref = \"op://<vault>/<item>/<field>\" }}` \
                 or `{{ backend = \"<name>\", secret = \"<secret-id>\" }}`, \
                 optionally with `fallbacks = [ <secret tables> ]` whose entries cannot carry `fallbacks` of their own",
                other.type_str()
            ))),
        }
    }
}

impl NamedSecretConfig {
    pub(in super::super) fn into_source(self) -> RawVarSource {
        match self {
            Self::WithFallbacks(chain) => RawVarSource::SecretWithFallbacks(chain),
            Self::Secret(raw) => RawVarSource::Secret(raw),
        }
    }
}
