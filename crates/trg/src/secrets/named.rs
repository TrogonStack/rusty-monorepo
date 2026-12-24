//! `[secrets.vars.<name>]`: a secret declared once and read by name.
//!
//! A table here is the same inline table an env var or a `--fallback` is
//! written as, so a value reads the same way wherever it is named. What this
//! adds is only the name, which lets a script say `trg secret get --name x`
//! instead of spelling out the address and every fallback as flags.

use std::fmt;

use serde::Deserialize;

use crate::config::{from_toml_value, RawSecretVar, RawVarSource, SecretVarError, WithFallbacks};

/// The name a `[secrets.vars.<name>]` table is declared under.
///
/// Limited to what a TOML bare key holds, so a secret can always be written as
/// `[secrets.vars.<name>]` without quoting and typed on the command line as it
/// is written in the file.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Deserialize)]
#[serde(try_from = "String")]
pub struct SecretName(String);

#[path = "named_types/__type_1_secretnameerror.rs"]
mod __type_1_secretnameerror;
pub use self::__type_1_secretnameerror::SecretNameError;

impl SecretName {
    pub fn parse(raw: &str) -> Result<Self, SecretNameError> {
        if raw.is_empty() {
            return Err(SecretNameError::Empty);
        }
        if !raw.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')) {
            return Err(SecretNameError::Characters(raw.to_string()));
        }
        Ok(Self(raw.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for SecretName {
    type Error = SecretNameError;

    fn try_from(raw: String) -> Result<Self, Self::Error> {
        Self::parse(&raw)
    }
}

impl std::str::FromStr for SecretName {
    type Err = SecretNameError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        Self::parse(raw)
    }
}

impl fmt::Display for SecretName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[path = "named_types/__type_2_namedsecretconfig.rs"]
mod __type_2_namedsecretconfig;
pub use self::__type_2_namedsecretconfig::NamedSecretConfig;

#[path = "named_types/__type_3_namedsecreterror.rs"]
mod __type_3_namedsecreterror;
pub use self::__type_3_namedsecreterror::NamedSecretError;

#[cfg(test)]
#[path = "named_tests.rs"]
mod tests;
