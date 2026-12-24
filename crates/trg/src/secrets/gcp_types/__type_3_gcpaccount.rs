#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Which `gcloud` identity a backend acts as, as `gcloud auth list` names it:
/// a user email or a service account email.
///
/// Structurally validated only. Whether `gcloud` holds credentials for it is
/// what `trg doctor` asks.
#[derive(Clone, PartialEq, Eq, Hash, Deserialize)]
#[serde(try_from = "String")]
pub struct GcpAccount(pub(super) String);

impl GcpAccount {
    pub fn parse(raw: &str) -> Result<Self, GcpAccountError> {
        let raw = raw.trim();
        if raw.is_empty() {
            return Err(GcpAccountError::Empty);
        }
        if raw.starts_with('-') {
            return Err(GcpAccountError::Dash(raw.to_string()));
        }
        Ok(Self(raw.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for GcpAccount {
    type Error = GcpAccountError;

    fn try_from(raw: String) -> Result<Self, Self::Error> {
        Self::parse(&raw)
    }
}

impl fmt::Display for GcpAccount {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl fmt::Debug for GcpAccount {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "GcpAccount({:?})", self.0)
    }
}
