#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Which signed-in `op` account a backend addresses.
///
/// Structurally validated only: `op --account` accepts a sign-in address, an
/// email, a user UUID or an account UUID, and which of those a value is can
/// only be settled by asking `op` (see [`OnePasswordBackend::accounts`]), not
/// by looking at the string.
#[derive(Clone, PartialEq, Eq, Hash, Deserialize)]
#[serde(try_from = "String")]
pub struct OpAccount(pub(super) String);

impl OpAccount {
    pub fn parse(raw: &str) -> Result<Self, AccountError> {
        let raw = raw.trim();
        if raw.is_empty() {
            return Err(AccountError::Empty);
        }
        if raw.starts_with('-') {
            return Err(AccountError::Dash(raw.to_string()));
        }
        Ok(Self(raw.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether `signed_in` is the account this addresses.
    ///
    /// Matched over every form `op --account` accepts, because the config may
    /// legitimately carry any of them and refusing to recognise the one a
    /// developer chose would report a correct config as pointing nowhere.
    ///
    /// That includes the sign-in subdomain on its own — `my` for
    /// `my.1password.com` — which `op` accepts and which its own docs use, but
    /// which `op account list` never prints as a field of its own.
    pub(super) fn addresses(&self, signed_in: &SignedInAccount) -> bool {
        let want = self.0.as_str();
        [
            signed_in.url.as_str(),
            signed_in.subdomain(),
            signed_in.email.as_str(),
            signed_in.user_uuid.as_str(),
            signed_in.account_uuid.as_str(),
        ]
        .into_iter()
        .any(|form| !form.is_empty() && form.eq_ignore_ascii_case(want))
    }
}

impl TryFrom<String> for OpAccount {
    type Error = AccountError;

    fn try_from(raw: String) -> Result<Self, Self::Error> {
        Self::parse(&raw)
    }
}

impl fmt::Display for OpAccount {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl fmt::Debug for OpAccount {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "OpAccount({:?})", self.0)
    }
}
