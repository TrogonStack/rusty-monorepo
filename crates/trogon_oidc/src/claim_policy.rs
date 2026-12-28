use std::str::FromStr;

use trogon_claims::{ClaimMatcher, RawClaims};

use crate::AuthConfigError;

/// Optional checks on the signed ID token after OIDC verification.
/// The default policy adds no checks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClaimPolicy {
    matcher: Option<ClaimMatcher>,
    verified_email: bool,
}

impl ClaimPolicy {
    /// Require the signed ID token to match the supplied claim rule.
    pub fn require(matcher: ClaimMatcher) -> Self {
        Self {
            matcher: Some(matcher),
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
        self.matcher.as_ref().is_none_or(|matcher| matcher.matches(claims))
            && (!self.verified_email || claims.verified_email().is_some())
    }
}

impl FromStr for ClaimPolicy {
    type Err = AuthConfigError;

    /// Parse one `NAME=VALUE` rule from configuration.
    fn from_str(input: &str) -> Result<Self, Self::Err> {
        Ok(Self::require(input.parse()?))
    }
}
