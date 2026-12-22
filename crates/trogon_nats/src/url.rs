//! Server URL userinfo. async-nats connects to the address in a server URL and
//! never sends a `user:password@` or `token@` prefix, so the prefix is taken
//! off the address and turned into authentication here.

use crate::auth::NatsAuth;
use crate::credential_value::CredentialValue;
use secrecy::SecretString;

/// Different servers carry different userinfo, so no single credential applies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConflictingUrlCredentials;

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

/// Decodes `%XX` escapes. A `%` not followed by two hex digits stays as written,
/// and bytes that are not UTF-8 after decoding are replaced.
fn decode(raw: &str) -> String {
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

/// A user and password become [`NatsAuth::UserPassword`]; a user alone is a
/// token, as the `nats` CLI reads `NATS_USER`. An empty user or password counts
/// as unset. Both are percent-decoded and kept as literals, never as references.
fn auth_from_userinfo(userinfo: &str) -> Option<NatsAuth> {
    let (user, password) = userinfo.split_once(':').unwrap_or((userinfo, ""));
    let user = decode(user);
    if user.is_empty() {
        return None;
    }
    let password = decode(password);
    Some(if password.is_empty() {
        NatsAuth::Token(CredentialValue::Literal(SecretString::from(user)))
    } else {
        NatsAuth::UserPassword {
            user,
            password: CredentialValue::Literal(SecretString::from(password)),
        }
    })
}

/// Strips userinfo from every server. The second value is the authentication the
/// userinfo asks for: `Ok(None)` when no server carries any, and an error when
/// servers carry different ones.
pub(crate) fn strip_userinfo(
    servers: Vec<String>,
) -> (Vec<String>, Result<Option<NatsAuth>, ConflictingUrlCredentials>) {
    let mut seen: Vec<&str> = Vec::new();
    let split: Vec<(String, Option<&str>)> = servers.iter().map(|server| split_userinfo(server)).collect();
    for userinfo in split.iter().filter_map(|(_, userinfo)| *userinfo) {
        if !seen.contains(&userinfo) {
            seen.push(userinfo);
        }
    }
    let auth = match seen.as_slice() {
        [] => Ok(None),
        [only] => Ok(auth_from_userinfo(only)),
        _ => Err(ConflictingUrlCredentials),
    };
    (split.into_iter().map(|(server, _)| server).collect(), auth)
}

#[cfg(test)]
mod tests;
