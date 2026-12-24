#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// A bundle-relative path on its way into an `href`.
///
/// Escaping and encoding answer different questions, and a link needs the second one.
/// `Escaped` leaves `#`, `?` and `%` untouched because they are harmless in text, but a
/// browser reads them in a URL as a fragment, a query and an escape. Artifact filenames
/// are chosen by the agent under evaluation, so all three are reachable, and a link
/// carrying one silently opens the wrong target or nothing at all.
///
/// Every byte outside the unreserved set is percent-encoded and only `/` survives as a
/// separator, which also leaves nothing that could close the attribute it sits in.
pub struct Href(pub(super) String);

impl Href {
    pub fn new(relative_path: &str) -> Self {
        let mut out = String::with_capacity(relative_path.len());
        for byte in relative_path.as_bytes() {
            match byte {
                b'/' => out.push('/'),
                b if b.is_ascii_alphanumeric() => out.push(char::from(*b)),
                b'-' | b'.' | b'_' | b'~' => out.push(char::from(*byte)),
                other => out.push_str(&format!("%{other:02X}")),
            }
        }
        Self(out)
    }
}

impl std::fmt::Display for Href {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
