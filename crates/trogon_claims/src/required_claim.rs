use std::str::FromStr;

use thiserror::Error;

use crate::{ClaimText, ClaimType, RawClaims, ValueObjectError};

/// A top-level claim that must equal or contain one exact string.
///
/// Parse `NAME=VALUE` using the first equals sign. Names exclude whitespace.
/// Values may contain internal spaces. Neither part accepts control characters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequiredClaim {
    name: ClaimType,
    value: ClaimText,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum RequiredClaimError {
    #[error("expected NAME=VALUE with a nonblank value and no surrounding whitespace")]
    InvalidSyntax,
    #[error(transparent)]
    InvalidName(#[from] ValueObjectError),
}

impl FromStr for RequiredClaim {
    type Err = RequiredClaimError;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        let (name, value) = input.split_once('=').ok_or(RequiredClaimError::InvalidSyntax)?;
        if name.chars().any(char::is_whitespace)
            || value.is_empty()
            || value.trim() != value
            || input.chars().any(char::is_control)
        {
            return Err(RequiredClaimError::InvalidSyntax);
        }
        Ok(Self {
            name: name.parse()?,
            value: value.to_owned().into(),
        })
    }
}

impl RequiredClaim {
    /// A mixed array fails even when one string matches. The caller must verify
    /// the credential before trusting the result.
    pub fn matches(&self, claims: &RawClaims) -> bool {
        let Some(value) = claims.get(&self.name) else {
            return false;
        };
        let Some(elements) = value.projected_elements() else {
            return value.claim_text().as_ref() == Some(&self.value);
        };
        let mut found = false;
        for element in elements {
            let Some(text) = element.claim_text() else {
                return false;
            };
            found |= text == self.value;
        }
        found
    }
}
