use std::str::FromStr;

use trogon_claims::{ClaimMatcher, RawClaims};

use crate::AuthConfigError;

/// Optional checks on the signed ID token after OIDC verification.
/// The default policy adds no checks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClaimPolicy {
    matchers: Vec<ClaimMatcher>,
    verified_email: bool,
}

impl ClaimPolicy {
    /// Add a rule. All rules must match the same verified ID token,
    /// including rules that check different values of the same claim.
    #[must_use]
    pub fn require(mut self, matcher: ClaimMatcher) -> Self {
        self.matchers.push(matcher);
        self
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
        self.matchers.iter().all(|matcher| matcher.matches(claims))
            && (!self.verified_email || claims.verified_email().is_some())
    }
}

impl FromStr for ClaimPolicy {
    type Err = AuthConfigError;

    /// Parse one `NAME=VALUE` rule from configuration.
    fn from_str(input: &str) -> Result<Self, Self::Err> {
        Ok(Self::default().require(input.parse()?))
    }
}
