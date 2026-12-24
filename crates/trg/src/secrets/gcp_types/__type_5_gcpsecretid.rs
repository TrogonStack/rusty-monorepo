#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// A Secret Manager secret id, the short name and not the
/// `projects/<p>/secrets/<id>` resource name.
///
/// A secret id is also a valid [`SecretPath`] (letters, digits, `-` and `_`
/// contain no `/`, `#` or dot segment), which is how errors that carry a path
/// can name one without inventing a placeholder.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct GcpSecretId(pub(super) String);

impl GcpSecretId {
    pub fn parse(raw: &str) -> Result<Self, GcpSecretIdError> {
        if raw.is_empty() {
            return Err(GcpSecretIdError::Empty);
        }
        if raw.len() > SECRET_ID_MAX_LEN {
            return Err(GcpSecretIdError::TooLong(raw.to_string()));
        }
        if !raw.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')) {
            return Err(GcpSecretIdError::Characters(raw.to_string()));
        }
        if raw.starts_with('-') {
            return Err(GcpSecretIdError::Dash(raw.to_string()));
        }
        Ok(Self(raw.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// This id as the path errors that name one carry.
    pub fn as_path(&self) -> SecretPath {
        SecretPath::parse(&self.0).expect("a secret id holds only characters a path allows")
    }
}

impl fmt::Display for GcpSecretId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl fmt::Debug for GcpSecretId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "GcpSecretId({:?})", self.0)
    }
}
