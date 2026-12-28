use crate::constants::SEED_PREFIXES;
use std::env::VarError;
use std::io;
use std::path::{Path, PathBuf};

mod credential_value;
mod env_lookup;
mod location;

pub use credential_value::CredentialValue;
pub use env_lookup::EnvLookupError;
pub use location::Location;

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
