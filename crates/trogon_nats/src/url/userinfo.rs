use std::fmt;

use super::decode_userinfo;

/// Decoded `user:password@` or `token@` userinfo. A missing password is empty.
///
/// The parts stay separate because a decoded `:` would otherwise look like the
/// separator, turning a token such as `a%3Ab` into a user and a password.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct UrlUserinfo {
    pub(crate) user: String,
    pub(crate) password: String,
}

impl UrlUserinfo {
    pub(super) fn parse(raw: &str) -> Self {
        let (user, password) = raw.split_once(':').unwrap_or((raw, ""));
        Self {
            user: decode_userinfo(user),
            password: decode_userinfo(password),
        }
    }
}

impl fmt::Debug for UrlUserinfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("UrlUserinfo(<redacted>)")
    }
}
