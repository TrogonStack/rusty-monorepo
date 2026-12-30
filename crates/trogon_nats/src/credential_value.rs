use crate::constants::SEED_PREFIXES;
use nkeys::KeyPair;
use std::env::VarError;
use std::io;
use std::path::{Path, PathBuf};

mod env_lookup;
mod location;
mod value;

pub use env_lookup::EnvLookupError;
pub use location::Location;
pub use value::CredentialValue;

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
    InvalidSeed(#[source] nkeys::error::Error),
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

/// Decodes `seed` and verifies its checksum, so a mistyped seed is reported here
/// and not as an authentication failure once the server answers.
pub(crate) fn key_pair_from_seed(seed: &str) -> Result<KeyPair, SettingError> {
    KeyPair::from_seed(seed).map_err(SettingError::InvalidSeed)
}

async fn read_file(path: &Path) -> Result<String, SettingError> {
    read_regular_file(path).await.map_err(|source| SettingError::Read {
        path: path.to_path_buf(),
        source,
    })
}

pub(crate) async fn read_regular_file(path: &Path) -> io::Result<String> {
    let metadata = tokio::fs::metadata(path).await?;
    if !metadata.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "credential path is not a regular file",
        ));
    }
    tokio::fs::read_to_string(path).await
}
