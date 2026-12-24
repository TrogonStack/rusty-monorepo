#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// One row of `op account list` — an account `op` on this machine can reach.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct SignedInAccount {
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub user_uuid: String,
    #[serde(default)]
    pub account_uuid: String,
}

impl SignedInAccount {
    /// The sign-in subdomain, `my` out of `my.1password.com`.
    ///
    /// Derived rather than read: `op account list` reports the full `url` and
    /// no separate field for this, though `--account` takes it.
    pub(super) fn subdomain(&self) -> &str {
        self.url.split('.').next().unwrap_or_default()
    }
}

impl fmt::Display for SignedInAccount {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (self.email.as_str(), self.url.as_str()) {
            ("", "") => f.write_str(&self.account_uuid),
            ("", url) => f.write_str(url),
            (email, "") => f.write_str(email),
            (email, url) => write!(f, "{email} ({url})"),
        }
    }
}
