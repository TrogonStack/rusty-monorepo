//! Server URL userinfo. async-nats connects to the address in a server URL and
//! never sends a `user:password@` or `token@` prefix, so the prefix is taken
//! off the address here; `auth` turns it into authentication.

use async_nats::ServerAddr;
use std::fmt;
use std::io;
use std::str::FromStr;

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
        raw.parse::<ServerAddr>().map(Self::from)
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

impl FromStr for NatsUrl {
    type Err = io::Error;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        Self::parse(raw)
    }
}

/// Different servers carry different userinfo, so no single credential applies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConflictingUrlCredentials;

pub(crate) fn redact_server_userinfo(server: &str) -> String {
    let authority_start = server.find("://").map_or(0, |scheme_end| scheme_end + 3);
    let Some(userinfo_end) = server[authority_start..].rfind('@') else {
        return server.to_owned();
    };
    let userinfo_end = authority_start + userinfo_end;

    format!("{}<redacted>{}", &server[..authority_start], &server[userinfo_end..])
}

/// Splits `server` into the address without userinfo and the raw userinfo.
///
/// Userinfo ends at the last `@` of the authority, so a password may carry a
/// raw `@`. A password with `/`, `?` or `#` must be percent-encoded, as in any URL.
fn split_userinfo(server: &str) -> (String, Option<&str>) {
    let authority_start = server.find("://").map_or(0, |scheme_end| scheme_end + 3);
    let rest = &server[authority_start..];
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    match rest[..authority_end].rfind('@') {
        None => (server.to_owned(), None),
        Some(at) => (
            format!("{}{}", &server[..authority_start], &rest[at + 1..]),
            Some(&rest[..at]),
        ),
    }
}

/// Decodes percent escapes in URL userinfo. A `%` not followed by two hex
/// digits stays as written, and bytes that are not UTF-8 after decoding are
/// replaced.
fn decode_userinfo(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let escaped = match (bytes[i], bytes.get(i + 1), bytes.get(i + 2)) {
            (b'%', Some(&high), Some(&low)) => hex(high).zip(hex(low)).map(|(h, l)| h << 4 | l),
            _ => None,
        };
        match escaped {
            Some(byte) => {
                out.push(byte);
                i += 3;
            }
            None => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex(digit: u8) -> Option<u8> {
    char::from(digit).to_digit(16).map(|value| value as u8)
}

/// Strips userinfo from every server. The second value is the decoded userinfo
/// the servers share: `Ok(None)` when no server carries any, and an error when
/// servers carry different ones.
pub(crate) fn strip_userinfo(servers: Vec<String>) -> (Vec<String>, Result<Option<String>, ConflictingUrlCredentials>) {
    let split: Vec<(String, Option<&str>)> = servers.iter().map(|server| split_userinfo(server)).collect();
    let mut seen: Vec<(String, &str)> = Vec::new();
    let userinfos = split.iter().filter_map(|(_, userinfo)| *userinfo);
    for userinfo in userinfos {
        let decoded = decode_userinfo(userinfo);
        if !seen.iter().any(|(known, _)| known == &decoded) {
            seen.push((decoded, userinfo));
        }
    }
    let auth = match seen.as_slice() {
        [] => Ok(None),
        [(decoded, _)] => Ok(Some(decoded.clone())),
        _ => Err(ConflictingUrlCredentials),
    };
    (split.into_iter().map(|(server, _)| server).collect(), auth)
}

#[cfg(test)]
#[path = "url_tests.rs"]
mod tests;
