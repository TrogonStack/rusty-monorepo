use std::str::FromStr;

use thiserror::Error;

use crate::{ClaimText, ClaimType, RawClaims, ValueObjectError};

/// Matches exact text in a top-level string claim or a flat array of strings.
///
/// Configuration strings split at the first `=`. Both parts allow internal
/// spaces. Use [`Self::new`] for literal names or values outside that syntax.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClaimMatcher {
    name: ClaimType,
    value: ClaimText,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum ClaimMatcherError {
    #[error("expected NAME=VALUE with nonempty parts, no surrounding whitespace and no control characters")]
    InvalidSyntax,
    #[error(transparent)]
    InvalidName(#[from] ValueObjectError),
}

impl FromStr for ClaimMatcher {
    type Err = ClaimMatcherError;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        let (name, value) = input.split_once('=').ok_or(ClaimMatcherError::InvalidSyntax)?;
        if name.trim() != name || value.is_empty() || value.trim() != value || input.chars().any(char::is_control) {
            return Err(ClaimMatcherError::InvalidSyntax);
        }
        Ok(Self::new(ClaimType::try_from(name)?, value.to_owned()))
    }
}

impl ClaimMatcher {
    /// Match the supplied name and text exactly, including whitespace.
    pub fn new(name: impl Into<ClaimType>, value: impl Into<ClaimText>) -> Self {
        Self {
            name: name.into(),
            value: value.into(),
        }
    }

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
