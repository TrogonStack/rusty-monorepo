use super::{read_file, sanitize_env_error, split_scheme, SettingError};
use secrecy::{ExposeSecret, SecretString};
use std::fmt;
use std::path::PathBuf;
use trogon_std::env::ReadEnv;

/// A configured value that is either a literal or a reference to where the
/// value lives (`file://path`, `env://NAME`).
#[derive(Clone)]
pub enum CredentialValue {
    Literal(SecretString),
    File(PathBuf),
    Env(String),
    /// A scheme that is recognized but not supported (`op`, `nsc`, `data`);
    /// kept so connecting reports it rather than sending the reference as a secret.
    Unsupported(String),
}

impl CredentialValue {
    /// Returns `None` for an empty value. Use [`CredentialValue::Literal`]
    /// directly for a value that must never be read as a reference.
    pub fn parse(raw: &str) -> Option<Self> {
        match split_scheme(raw) {
            Some((scheme, rest)) if scheme.eq_ignore_ascii_case("file") => Some(Self::File(PathBuf::from(rest))),
            Some((scheme, rest)) if scheme.eq_ignore_ascii_case("env") => Some(Self::Env(rest.to_owned())),
            Some((scheme, _)) if ["op", "nsc", "data"].iter().any(|s| scheme.eq_ignore_ascii_case(s)) => {
                Some(Self::Unsupported(scheme.to_ascii_lowercase()))
            }
            _ if raw.is_empty() => None,
            _ => Some(Self::Literal(SecretString::from(raw))),
        }
    }

    pub async fn resolve(&self, env: &impl ReadEnv) -> Result<String, SettingError> {
        match self {
            Self::Literal(value) => Ok(value.expose_secret().to_owned()),
            Self::File(path) => read_file(path)
                .await
                .map(|contents| contents.trim_end_matches(['\r', '\n']).to_owned()),
            Self::Env(name) => env.var(name).map_err(|source| SettingError::EnvUnset {
                name: name.clone(),
                source: sanitize_env_error(source),
            }),
            Self::Unsupported(scheme) => Err(SettingError::UnsupportedScheme(scheme.clone())),
        }
    }
}

impl fmt::Debug for CredentialValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Literal(_) => f.debug_tuple("Literal").field(&"<redacted>").finish(),
            Self::File(path) => f.debug_tuple("File").field(path).finish(),
            Self::Env(name) => f.debug_tuple("Env").field(name).finish(),
            Self::Unsupported(scheme) => f.debug_tuple("Unsupported").field(scheme).finish(),
        }
    }
}
