#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// The Google Cloud project id a backend reads and writes secrets in.
///
/// An id and not a number or a display name, because those are not what
/// `--project` takes and a typo there should be refused while the config is in
/// view. The id grammar also rules out a leading `-`, which `gcloud` would read
/// as a flag.
#[derive(Clone, PartialEq, Eq, Hash, Deserialize)]
#[serde(try_from = "String")]
pub struct GcpProject(pub(super) String);

impl GcpProject {
    pub fn parse(raw: &str) -> Result<Self, GcpProjectError> {
        let raw = raw.trim();
        if raw.is_empty() {
            return Err(GcpProjectError::Empty);
        }
        let bytes = raw.as_bytes();
        let well_formed = (6..=30).contains(&bytes.len())
            && bytes[0].is_ascii_lowercase()
            && bytes[bytes.len() - 1] != b'-'
            && bytes
                .iter()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-');
        if !well_formed {
            return Err(GcpProjectError::Shape(raw.to_string()));
        }
        Ok(Self(raw.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for GcpProject {
    type Error = GcpProjectError;

    fn try_from(raw: String) -> Result<Self, Self::Error> {
        Self::parse(&raw)
    }
}

impl fmt::Display for GcpProject {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl fmt::Debug for GcpProject {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "GcpProject({:?})", self.0)
    }
}
