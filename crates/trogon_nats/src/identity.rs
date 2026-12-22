use std::fmt;

use crate::credential_value::{CredentialValue, Location};

/// The identity a connection proves, chosen exclusively; see
/// [`NatsSettings`](crate::settings::NatsSettings) for the precedence. A token
/// is not an identity: it travels next to one in [`NatsAuth`].
///
/// `Credentials`, `NKey`, and `Jwt` resolve from settings, but connecting with
/// them fails with [`SettingError::SigningUnsupported`](crate::SettingError::SigningUnsupported)
/// until NKey signing is supported.
#[derive(Clone, Default)]
pub enum NatsIdentity {
    /// A `.creds` file.
    Credentials(Location),
    /// An NKey seed file. Never an inline seed.
    NKey(Location),
    UserPassword {
        user: String,
        password: CredentialValue,
    },
    /// A user JWT, signed with `seed` when present and sent as a bearer JWT
    /// otherwise.
    Jwt {
        jwt: CredentialValue,
        seed: Option<CredentialValue>,
    },
    #[default]
    None,
}

/// Secret-bearing values are redacted by their own `Debug`.
impl fmt::Debug for NatsIdentity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Credentials(location) => f.debug_tuple("Credentials").field(location).finish(),
            Self::NKey(location) => f.debug_tuple("NKey").field(location).finish(),
            Self::UserPassword { user, password } => f
                .debug_struct("UserPassword")
                .field("user", user)
                .field("password", password)
                .finish(),
            Self::Jwt { jwt, seed } => f.debug_struct("Jwt").field("jwt", jwt).field("seed", seed).finish(),
            Self::None => f.write_str("None"),
        }
    }
}

impl NatsIdentity {
    pub(crate) fn description(&self) -> &'static str {
        match self {
            Self::Credentials(_) => "credentials file",
            Self::NKey(_) => "NKey",
            Self::UserPassword { .. } => "user/password",
            Self::Jwt { seed: Some(_), .. } => "JWT",
            Self::Jwt { seed: None, .. } => "JWT without signature",
            Self::None => "none",
        }
    }
}
