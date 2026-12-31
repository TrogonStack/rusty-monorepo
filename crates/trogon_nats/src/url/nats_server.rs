use std::fmt;

use super::{redact_server_list, redact_server_userinfo, split_userinfo};

/// One server address to dial. Its debug output never shows a credential, even
/// one that a malformed URL left in the address.
///
/// What to show is decided before the address is taken apart: a piece of a
/// password split at a comma looks like any other host by itself.
#[derive(Clone, PartialEq, Eq)]
pub struct NatsServer {
    address: String,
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
                (Self { address, redacted }, userinfo)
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
        Self { address, redacted }
    }
}

impl From<&str> for NatsServer {
    fn from(address: &str) -> Self {
        Self::from(address.to_owned())
    }
}

impl AsRef<str> for NatsServer {
    fn as_ref(&self) -> &str {
        &self.address
    }
}

impl PartialEq<&str> for NatsServer {
    fn eq(&self, other: &&str) -> bool {
        self.address == *other
    }
}

impl fmt::Debug for NatsServer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.redacted, f)
    }
}
