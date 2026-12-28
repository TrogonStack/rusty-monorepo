use async_nats::ServerAddr;
use std::fmt;
use std::io;
use std::str::FromStr;

use super::redact_server_userinfo;

/// A validated NATS server URL owned by this crate.
///
/// The value uses async-nats' validated server address internally, while this
/// type keeps the public API independent of the transport crate and redacts
/// URL credentials from its debug representation.
#[derive(Clone, Eq, Hash, PartialEq)]
pub struct NatsUrl(ServerAddr);

impl NatsUrl {
    /// Parses a NATS server URL, accepting the same schemes and bare addresses
    /// as async-nats' [`ServerAddr`].
    pub fn parse(raw: &str) -> Result<Self, io::Error> {
        Self::try_from(raw)
    }

    pub fn as_str(&self) -> &str {
        self.0.as_url_str()
    }

    #[cfg(feature = "test-support")]
    pub(crate) fn scheme(&self) -> &str {
        self.0.scheme()
    }
}

impl fmt::Debug for NatsUrl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("NatsUrl")
            .field(&redact_server_userinfo(self.as_str()))
            .finish()
    }
}

impl From<ServerAddr> for NatsUrl {
    fn from(value: ServerAddr) -> Self {
        Self(value)
    }
}

impl AsRef<str> for NatsUrl {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl TryFrom<&str> for NatsUrl {
    type Error = io::Error;

    fn try_from(raw: &str) -> Result<Self, Self::Error> {
        raw.parse::<ServerAddr>().map(Self::from)
    }
}

impl FromStr for NatsUrl {
    type Err = io::Error;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        Self::parse(raw)
    }
}
