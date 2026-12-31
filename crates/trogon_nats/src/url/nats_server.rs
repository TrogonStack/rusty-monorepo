use secrecy::{ExposeSecret, SecretString};

use super::{redact_server_list, redact_server_userinfo, split_userinfo};

/// One server address to dial. The address is a secret because a malformed URL
/// can leave a credential in it.
///
/// What to show is decided before the address is taken apart: a piece of a
/// password split at a comma looks like any other host by itself.
#[derive(Debug, Clone)]
pub struct NatsServer {
    address: SecretString,
    redacted: String,
}

impl NatsServer {
    /// Takes the userinfo off every server and returns it next to the address.
    pub(super) fn split_list(servers: &[String]) -> Vec<(Self, Option<&str>)> {
        servers
            .iter()
            .zip(redact_server_list(servers))
            .map(|(server, redacted)| {
                let (address, userinfo) = split_userinfo(server);
                (
                    Self {
                        address: address.into(),
                        redacted,
                    },
                    userinfo,
                )
            })
            .collect()
    }

    pub(crate) fn redacted(&self) -> &str {
        &self.redacted
    }
}

impl From<String> for NatsServer {
    fn from(address: String) -> Self {
        let redacted = redact_server_userinfo(&address);
        Self {
            address: address.into(),
            redacted,
        }
    }
}

impl From<&str> for NatsServer {
    fn from(address: &str) -> Self {
        Self::from(address.to_owned())
    }
}

impl AsRef<str> for NatsServer {
    fn as_ref(&self) -> &str {
        self.address.expose_secret()
    }
}

impl PartialEq<&str> for NatsServer {
    fn eq(&self, other: &&str) -> bool {
        self.as_ref() == *other
    }
}
