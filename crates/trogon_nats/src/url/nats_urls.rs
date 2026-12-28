use std::fmt;

use super::redact_server_userinfo;

/// A raw comma-separated NATS server list whose debug output never exposes URL userinfo.
#[derive(Clone, Eq, Hash, PartialEq)]
pub struct NatsUrls(String);

impl AsRef<str> for NatsUrls {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl From<&str> for NatsUrls {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

impl From<String> for NatsUrls {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl fmt::Debug for NatsUrls {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let redacted = self
            .0
            .split(',')
            .map(|server| redact_server_userinfo(server.trim()))
            .collect::<Vec<_>>()
            .join(",");
        f.debug_tuple("NatsUrls").field(&redacted).finish()
    }
}
