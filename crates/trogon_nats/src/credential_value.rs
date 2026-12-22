use crate::constants::SEED_PREFIXES;
use crate::env::ReadEnv;
use secrecy::{ExposeSecret, SecretString};
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

/// A setting that cannot be used as written.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum SettingError {
    #[error("scheme `{0}` is not supported")]
    UnsupportedScheme(String),
    #[error("cannot read {}: {source}", path.display())]
    Read {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("environment variable `{0}` is not set")]
    EnvUnset(String),
    #[error("invalid NKey seed: {0}")]
    InvalidSeed(String),
    #[error("cannot read the NKey seed file: {0}")]
    SeedFileRead(#[source] io::Error),
    #[error("no NKey seed found in the NKey seed file")]
    NoSeedFound,
    #[error("must be set together with {0}")]
    MissingCompanion(&'static str),
    #[error("cannot be combined with {0}")]
    ConflictsWith(&'static str),
    #[error("`{value}` is not one of {}", accepted.join(", "))]
    UnrecognizedValue {
        value: String,
        accepted: &'static [&'static str],
    },
    /// The setting needs a Cargo feature this build of the crate lacks. Connecting
    /// fails instead of proceeding without the authentication that was asked for.
    #[error("requires the `{0}` crate feature")]
    FeatureDisabled(&'static str),
    #[error("the servers carry different credentials, so none can be chosen")]
    ConflictingUserinfo,
}

fn split_scheme(raw: &str) -> Option<(&str, &str)> {
    let end = raw.find(':')?;
    let scheme = &raw[..end];
    let mut chars = scheme.chars();
    let starts_alphabetic = chars.next().is_some_and(|c| c.is_ascii_alphabetic());
    let well_formed = chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
    if scheme.len() < 2 || !starts_alphabetic || !well_formed {
        return None;
    }
    let rest = &raw[end + 1..];
    Some((scheme, rest.strip_prefix("//").unwrap_or(rest)))
}

/// Checks that `seed` is an NKey seed.
///
/// With the `nkeys` feature this decodes the seed. Without it the `nkeys` crate
/// is not linked, so the check is a shape heuristic: 58 base32 characters
/// starting with one of [`SEED_PREFIXES`]. It cannot verify the checksum, which
/// is acceptable because that build never signs with the seed.
#[cfg(feature = "nkeys")]
pub(crate) fn validate_seed(seed: &str) -> Result<(), SettingError> {
    nkeys::KeyPair::from_seed(seed)
        .map(|_| ())
        .map_err(|error| SettingError::InvalidSeed(error.to_string()))
}

#[cfg(not(feature = "nkeys"))]
pub(crate) fn validate_seed(seed: &str) -> Result<(), SettingError> {
    const SEED_LENGTH: usize = 58;
    let shaped = seed.len() == SEED_LENGTH
        && SEED_PREFIXES.iter().any(|prefix| seed.starts_with(prefix))
        && seed
            .bytes()
            .all(|b| b.is_ascii_uppercase() || (b'2'..=b'7').contains(&b));
    if shaped {
        Ok(())
    } else {
        Err(SettingError::InvalidSeed("not shaped like an NKey seed".to_owned()))
    }
}

/// A filesystem location written as a bare path or as `file://path`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Location {
    Path(PathBuf),
    Unsupported(String),
}

impl Location {
    /// Returns `None` for an empty value.
    pub fn parse(raw: &str) -> Option<Self> {
        if raw.is_empty() {
            return None;
        }
        Some(match split_scheme(raw) {
            Some((scheme, rest)) if scheme.eq_ignore_ascii_case("file") => Self::Path(PathBuf::from(rest)),
            Some((scheme, _)) => Self::Unsupported(scheme.to_ascii_lowercase()),
            None => Self::Path(PathBuf::from(raw)),
        })
    }

    pub fn path(&self) -> Result<&Path, SettingError> {
        match self {
            Self::Path(path) => Ok(path),
            Self::Unsupported(scheme) => Err(SettingError::UnsupportedScheme(scheme.clone())),
        }
    }

    /// Reads an NKey seed from a plain or decorated seed file (including a
    /// `.creds` file), taking the first line that starts with a seed prefix.
    /// Errors never echo the path, because a mistyped inline seed is read as
    /// a path.
    pub async fn read_seed(&self) -> Result<String, SettingError> {
        let path = self.path()?;
        let contents = tokio::fs::read_to_string(path)
            .await
            .map_err(SettingError::SeedFileRead)?;
        let seed = contents
            .lines()
            .map(str::trim)
            .find(|line| SEED_PREFIXES.iter().any(|prefix| line.starts_with(prefix)))
            .ok_or(SettingError::NoSeedFound)?;
        validate_seed(seed)?;
        Ok(seed.to_owned())
    }
}

/// An NKey seed given inline, as a seed file location, or as an `env://NAME`
/// reference to the variable holding it. A value that parses as a seed is used
/// inline; any other value that is not an `env://` reference is a bare or
/// `file://` path, which is how the `nats` CLI reads `NATS_NKEY`.
#[derive(Clone)]
pub enum NKeySeed {
    Inline(SecretString),
    File(Location),
    Env(String),
}

impl NKeySeed {
    /// Returns `None` for an empty value. Whether a value counts as an inline
    /// seed is decided by [`validate_seed`]'s rules for the enabled features.
    pub fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw.trim();
        if validate_seed(trimmed).is_ok() {
            return Some(Self::Inline(SecretString::from(trimmed)));
        }
        match split_scheme(trimmed) {
            Some((scheme, name)) if scheme.eq_ignore_ascii_case("env") => Some(Self::Env(name.to_owned())),
            _ => Location::parse(trimmed).map(Self::File),
        }
    }

    pub async fn resolve(&self, env: &impl ReadEnv) -> Result<String, SettingError> {
        match self {
            Self::Inline(seed) => Ok(seed.expose_secret().to_owned()),
            Self::File(location) => location.read_seed().await,
            Self::Env(name) => {
                let value = env.var(name).map_err(|_| SettingError::EnvUnset(name.clone()))?;
                let seed = value.trim();
                validate_seed(seed)?;
                Ok(seed.to_owned())
            }
        }
    }
}

impl fmt::Debug for NKeySeed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Inline(_) => f.debug_tuple("Inline").field(&"<redacted>").finish(),
            Self::File(_) => f.debug_tuple("File").field(&"<redacted>").finish(),
            Self::Env(name) => f.debug_tuple("Env").field(name).finish(),
        }
    }
}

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
            Self::Env(name) => env.var(name).map_err(|_| SettingError::EnvUnset(name.clone())),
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

async fn read_file(path: &Path) -> Result<String, SettingError> {
    tokio::fs::read_to_string(path)
        .await
        .map_err(|source| SettingError::Read {
            path: path.to_path_buf(),
            source,
        })
}

#[cfg(test)]
mod tests;
