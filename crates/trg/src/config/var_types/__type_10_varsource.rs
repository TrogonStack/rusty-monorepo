#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// A value source for `[mcp.servers.<name>.vars]` entries.
///
/// `Literal` is a bare TOML string; `Env` is an inline `{ env, default? }`
/// table; `Secret` is an inline secret declaration, whose addressing fields
/// depend on the backend it names; `SecretWithFallbacks` is that same
/// declaration plus further ones to read, in order, when it cannot answer.
/// `VarSource` is intentionally accepted only inside a `vars` table, never directly
/// in `url` or header values.
///
/// Generic over the secret payload rather than holding a half-filled
/// [`SecretVar`], so that "read from the file, backend not yet known" and
/// "checked against the backend it names" are different types and a resolved
/// tree cannot be built by forgetting a step.
#[derive(Clone, Debug)]
pub enum VarSource<S = SecretVar> {
    Literal(String),
    Env { env: String, default: Option<String> },
    Secret(S),
    SecretWithFallbacks(Box<WithFallbacks<S>>),
}

/// Read by what the value is rather than by trying each variant in turn, so a
/// secret table that is shaped wrongly is reported as that table's own mistake
/// and not as "none of these matched".
impl<'de, S: Deserialize<'de>> Deserialize<'de> for VarSource<S> {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Self::from_toml_value(toml::Value::deserialize(deserializer)?)
    }
}

impl<'de, S: Deserialize<'de>> VarSource<S> {
    pub(crate) fn from_toml_value<E: serde::de::Error>(value: toml::Value) -> Result<Self, E> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct EnvFields {
            env: String,
            #[serde(default)]
            default: Option<String>,
        }

        match value {
            toml::Value::String(literal) => Ok(Self::Literal(literal)),
            toml::Value::Table(table) if table.contains_key("env") => {
                let EnvFields { env, default } = from_toml_value(toml::Value::Table(table))?;
                Ok(Self::Env { env, default })
            }
            toml::Value::Table(table) if table.contains_key("fallbacks") => Ok(Self::SecretWithFallbacks(Box::new(
                from_toml_value(toml::Value::Table(table))?,
            ))),
            toml::Value::Table(table) if table.contains_key("backend") => {
                Ok(Self::Secret(from_toml_value(toml::Value::Table(table))?))
            }
            toml::Value::Table(_) => Err(E::custom(format!("invalid table, {VAR_SOURCE_EXPECTED}"))),
            other => Err(E::custom(format!(
                "invalid type: {}, {VAR_SOURCE_EXPECTED}",
                other.type_str()
            ))),
        }
    }
}

impl<S> VarSource<S> {
    /// The backend read this source needs before it can resolve, if any.
    pub fn secret(&self) -> Option<&S> {
        match self {
            VarSource::Secret(v) => Some(v),
            VarSource::Literal(_) | VarSource::Env { .. } | VarSource::SecretWithFallbacks(_) => None,
        }
    }

    /// Whether this source reads from a secrets backend at all, in either
    /// form.
    pub fn reads_secret(&self) -> bool {
        matches!(self, VarSource::Secret(_) | VarSource::SecretWithFallbacks(_))
    }
}

impl VarSource {
    /// The read this source needs fetched, if it has one.
    ///
    /// `None` for a source that reads no secret.
    pub fn secret_read(&self) -> Option<SecretRead> {
        match self {
            VarSource::Secret(v) => Some(SecretRead::single(v.clone())),
            VarSource::SecretWithFallbacks(v) => {
                Some(SecretRead::with_fallbacks(v.primary.clone(), v.fallbacks.clone()))
            }
            VarSource::Literal(_) | VarSource::Env { .. } => None,
        }
    }

    pub fn resolve(&self, fetched: &FetchedSecrets) -> Result<String, VarResolveError> {
        self.resolve_with_env(fetched, &|name| std::env::var(name).ok())
    }

    pub(in super::super) fn resolve_with_env(
        &self,
        fetched: &FetchedSecrets,
        environment: &impl Fn(&str) -> Option<String>,
    ) -> Result<String, VarResolveError> {
        match self {
            VarSource::Literal(s) => Ok(s.clone()),
            VarSource::Env { env, default } => resolve_env_with(env, default.as_deref(), environment),
            // Absent here means the caller resolved without fetching first,
            // which is a wiring mistake rather than anything the config said.
            VarSource::Secret(_) | VarSource::SecretWithFallbacks(_) => {
                let read = self.secret_read().expect("a secret source has a read");
                fetched
                    .get(&read)
                    .map(|s| s.expose_secret().to_string())
                    .ok_or(VarResolveError::SecretNotFetched(read))
            }
        }
    }
}
