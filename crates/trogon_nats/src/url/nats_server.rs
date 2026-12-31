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
    loggable: String,
}

impl NatsServer {
    /// Takes the userinfo off every server and returns it next to the address.
    pub(super) fn split_list(servers: &[String]) -> Vec<(Self, Option<&str>)> {
        let servers: Vec<&str> = servers.iter().map(|server| server.trim()).collect();
        servers
            .iter()
            .zip(redact_server_list(&servers))
            .map(|(server, loggable)| {
                let (address, userinfo) = split_userinfo(server);
                (
                    Self {
                        address: address.into(),
                        loggable,
                    },
                    userinfo,
                )
            })
            .collect()
    }

    pub(crate) fn loggable(&self) -> &str {
        &self.loggable
    }
}

impl From<String> for NatsServer {
    fn from(address: String) -> Self {
        let loggable = redact_server_userinfo(&address);
        Self {
            address: address.into(),
            loggable,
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
