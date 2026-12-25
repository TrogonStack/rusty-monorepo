use crate::constants::SEED_PREFIXES;
use secrecy::{ExposeSecret, SecretString};
use std::env::VarError;
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use trogon_std::env::ReadEnv;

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
    #[error("environment variable `{name}` is not set")]
    EnvUnset {
        name: String,
        #[source]
        source: EnvLookupError,
    },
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
    /// The setting asks for NKey signing (creds file, NKey seed, or JWT), which
    /// this crate does not support yet. Connecting fails instead of proceeding
    /// without the authentication that was asked for.
    #[error("NKey signing (creds files, NKey seeds, JWT) is not supported yet")]
    SigningUnsupported,
    #[error("the servers carry different credentials, so none can be chosen")]
    ConflictingUserinfo,
    /// A second token: the other one is already in use as a token.
    #[error("is a second token, because {0} without a password is already used as one")]
    SecondToken(&'static str),
    /// A standard connection variable this crate cannot honor. Connecting fails
    /// instead of ignoring it and reaching a different server than intended.
    #[error("is not supported by this client; unset it")]
    UnsupportedVariable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum EnvLookupError {
    #[error("variable is not present")]
    NotPresent,
    #[error("variable is not valid Unicode")]
    NotUnicode,
}

fn sanitize_env_error(error: VarError) -> EnvLookupError {
    match error {
        VarError::NotPresent => EnvLookupError::NotPresent,
        VarError::NotUnicode(_) => EnvLookupError::NotUnicode,
    }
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

/// Checks that `seed` is shaped like an NKey seed: 58 base32 characters
/// starting with one of [`SEED_PREFIXES`]. It cannot verify the checksum,
/// which is acceptable because the crate never signs with the seed.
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
        ensure_regular_file(path).await.map_err(SettingError::SeedFileRead)?;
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

async fn read_file(path: &Path) -> Result<String, SettingError> {
    ensure_regular_file(path).await.map_err(|source| SettingError::Read {
        path: path.to_path_buf(),
        source,
    })?;
    tokio::fs::read_to_string(path)
        .await
        .map_err(|source| SettingError::Read {
            path: path.to_path_buf(),
            source,
        })
}

async fn ensure_regular_file(path: &Path) -> io::Result<()> {
    let metadata = tokio::fs::metadata(path).await?;
    if metadata.is_file() {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "credential path is not a regular file",
        ))
    }
}
