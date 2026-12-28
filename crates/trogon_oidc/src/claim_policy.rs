use std::str::FromStr;

use trogon_claims::{ClaimText, ClaimType, RawClaims, RequiredClaim};

use crate::AuthConfigError;

/// Optional checks on the signed ID token after OIDC verification.
/// The default policy adds no checks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClaimPolicy {
    claim: Option<RequiredClaim>,
    verified_email: bool,
}

impl ClaimPolicy {
    /// Require an exact string or membership in a flat array of strings.
    /// Both the claim name and the expected text are literal.
    pub fn require(name: impl Into<ClaimType>, value: impl Into<ClaimText>) -> Self {
        Self::with_claim(RequiredClaim::new(name.into(), value.into()))
    }

    fn with_claim(claim: RequiredClaim) -> Self {
        Self {
            claim: Some(claim),
            ..Self::default()
        }
    }

    /// Also require a nonblank email and the issuer's boolean verification assertion.
    #[must_use]
    pub fn require_verified_email(mut self) -> Self {
        self.verified_email = true;
        self
    }

    /// Whether the application should request the email scope.
    pub fn requires_verified_email(&self) -> bool {
        self.verified_email
    }

    pub(super) fn accepts(&self, claims: &RawClaims) -> bool {
        self.claim.as_ref().is_none_or(|claim| claim.matches(claims))
            && (!self.verified_email || claims.verified_email().is_some())
    }
}

impl FromStr for ClaimPolicy {
    type Err = AuthConfigError;

    /// Parse one `NAME=VALUE` rule from configuration.
    fn from_str(input: &str) -> Result<Self, Self::Err> {
        Ok(Self::with_claim(input.parse()?))
    }
}
