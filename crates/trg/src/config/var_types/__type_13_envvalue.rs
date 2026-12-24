#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// A value for `[exec.<name>.env]`: either one `VarSource`, or an array of
/// them concatenated in order.
///
/// Unlike `VarTemplate` (used for `url`/headers), each array element may be a
/// full `VarSource`, including `{ env = ... }` and a secret declaration,
/// because an exec entry's `env` table has no separate `vars` table to route
/// an indirect reference through; it is already the one place these bindings
/// live.
#[derive(Clone, Debug)]
pub enum EnvValue<S = SecretVar> {
    Scalar(VarSource<S>),
    Composed(Vec<VarSource<S>>),
}

impl<'de, S: Deserialize<'de>> Deserialize<'de> for EnvValue<S> {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match toml::Value::deserialize(deserializer)? {
            toml::Value::Array(items) => items
                .into_iter()
                .map(VarSource::from_toml_value)
                .collect::<Result<Vec<_>, _>>()
                .map(Self::Composed),
            single => VarSource::from_toml_value(single).map(Self::Scalar),
        }
    }
}

impl<S> EnvValue<S> {
    /// Every backend read this value needs before it can resolve.
    pub fn secrets(&self) -> Vec<&S> {
        match self {
            EnvValue::Scalar(v) => v.secret().into_iter().collect(),
            EnvValue::Composed(segs) => segs.iter().filter_map(|s| s.secret()).collect(),
        }
    }
}

impl EnvValue {
    /// Every read this value needs fetched before it can resolve.
    pub fn secret_reads(&self) -> Vec<SecretRead> {
        match self {
            EnvValue::Scalar(v) => v.secret_read().into_iter().collect(),
            EnvValue::Composed(segs) => segs.iter().filter_map(VarSource::secret_read).collect(),
        }
    }
}

impl EnvValue {
    pub fn resolve(&self, fetched: &FetchedSecrets) -> Result<String, VarResolveError> {
        self.resolve_with_env(fetched, &|name| std::env::var(name).ok())
    }

    pub(in super::super) fn resolve_with_env(
        &self,
        fetched: &FetchedSecrets,
        environment: &impl Fn(&str) -> Option<String>,
    ) -> Result<String, VarResolveError> {
        match self {
            EnvValue::Scalar(v) => v.resolve_with_env(fetched, environment),
            EnvValue::Composed(segs) => {
                let mut out = String::new();
                for s in segs {
                    out.push_str(&s.resolve_with_env(fetched, environment)?);
                }
                Ok(out)
            }
        }
    }
}
