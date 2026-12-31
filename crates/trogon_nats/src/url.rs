//! Server URL userinfo. async-nats connects to the address in a server URL and
//! never sends a `user:password@` or `token@` prefix, so the prefix is taken
//! off the address here; `auth` turns it into authentication.

mod conflicting_credentials;
mod nats_server;
mod nats_url;
mod nats_urls;
mod userinfo;

pub use conflicting_credentials::ConflictingUrlCredentials;
pub use nats_server::NatsServer;
pub use nats_url::NatsUrl;
pub use nats_urls::NatsUrls;
pub(crate) use userinfo::UrlUserinfo;

const REDACTED: &str = "<redacted>";

/// Where the authority starts: after `scheme://`, or at 0 without a scheme. Only
/// a scheme NATS uses counts, because a password can hold `://` too.
fn authority_start(server: &str) -> usize {
    match server.split_once("://") {
        Some((scheme, _))
            if ["nats", "tls", "ws", "wss"]
                .iter()
                .any(|known| scheme.eq_ignore_ascii_case(known)) =>
        {
            scheme.len() + "://".len()
        }
        _ => 0,
    }
}

pub(crate) fn redact_server_userinfo(server: &str) -> String {
    let authority_start = authority_start(server);
    let Some(userinfo_end) = server[authority_start..].rfind('@') else {
        return server.to_owned();
    };
    let userinfo_end = authority_start + userinfo_end;

    format!("{}{REDACTED}{}", &server[..authority_start], &server[userinfo_end..])
}

/// Redacts servers that were split at commas. Userinfo without a scheme may be
/// the end of a credential that held a raw comma, so everything back to the
/// scheme it would have started after is hidden too, even if that hides a real
/// address.
fn redact_server_list<S: AsRef<str>>(servers: &[S]) -> Vec<String> {
    let mut hiding = false;
    let mut redacted: Vec<String> = servers
        .iter()
        .rev()
        .map(|server| {
            let server = server.as_ref();
            let shown = if hiding {
                REDACTED.to_owned()
            } else {
                redact_server_userinfo(server)
            };
            hiding = authority_start(server) == 0 && (hiding || server.contains('@'));
            shown
        })
        .collect();
    redacted.reverse();
    redacted
}

/// Splits `server` into the address without userinfo and the raw userinfo.
///
/// Userinfo ends at the last `@` of the authority, so a password may carry a
/// raw `@`. A password with `/`, `?` or `#` must be percent-encoded, as in any URL.
fn split_userinfo(server: &str) -> (String, Option<&str>) {
    let authority_start = authority_start(server);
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

/// Strips userinfo from every server. The second value is the userinfo the
/// servers share: `Ok(None)` when no server carries any, and an error when
/// servers carry different ones.
pub(crate) fn strip_userinfo(
    servers: Vec<String>,
) -> (Vec<NatsServer>, Result<Option<UrlUserinfo>, ConflictingUrlCredentials>) {
    let split = NatsServer::split_list(&servers);
    let mut userinfos = split
        .iter()
        .filter_map(|(_, userinfo)| *userinfo)
        .map(UrlUserinfo::parse);
    let shared = userinfos.next();
    let auth = if userinfos.all(|userinfo| Some(&userinfo) == shared.as_ref()) {
        Ok(shared)
    } else {
        Err(ConflictingUrlCredentials)
    };
    (split.into_iter().map(|(server, _)| server).collect(), auth)
}

#[cfg(test)]
#[path = "url_tests.rs"]
mod tests;
