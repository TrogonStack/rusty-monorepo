use secrecy::{ExposeSecret, SecretString};

use super::decode_userinfo;

/// Decoded `user:password@` or `token@` userinfo. A missing password is empty.
///
/// The parts stay separate because a decoded `:` would otherwise look like the
/// separator, turning a token such as `a%3Ab` into a user and a password. The
/// user is a secret too, because by itself it is a token.
#[derive(Debug, Clone)]
pub(crate) struct UrlUserinfo {
    pub(crate) user: SecretString,
    pub(crate) password: SecretString,
}

impl UrlUserinfo {
    pub(super) fn parse(raw: &str) -> Self {
        let (user, password) = raw.split_once(':').unwrap_or((raw, ""));
        Self {
            user: decode_userinfo(user).into(),
            password: decode_userinfo(password).into(),
        }
    }
}

impl PartialEq for UrlUserinfo {
    fn eq(&self, other: &Self) -> bool {
        self.user.expose_secret() == other.user.expose_secret()
            && self.password.expose_secret() == other.password.expose_secret()
    }
}
