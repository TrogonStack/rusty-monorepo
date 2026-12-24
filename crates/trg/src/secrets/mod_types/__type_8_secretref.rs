#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// The parsed `"<path>#<key>"` form used by config references.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecretRef {
    pub(super) path: SecretPath,
    pub(super) key: SecretKey,
}

impl SecretRef {
    pub fn parse(raw: &str) -> Result<Self, RefError> {
        let mut parts = raw.splitn(2, '#');
        let (Some(path), Some(key)) = (parts.next(), parts.next()) else {
            return Err(RefError::Shape(raw.to_string()));
        };
        if key.contains('#') {
            return Err(RefError::Shape(raw.to_string()));
        }
        let path = SecretPath::parse(path).map_err(|cause| RefError::Path {
            reference: raw.to_string(),
            cause,
        })?;
        let key = SecretKey::parse(key).map_err(|cause| RefError::Key {
            reference: raw.to_string(),
            cause,
        })?;
        Ok(Self { path, key })
    }

    pub fn path(&self) -> &SecretPath {
        &self.path
    }

    pub fn key(&self) -> &SecretKey {
        &self.key
    }
}

impl fmt::Display for SecretRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}#{}", self.path, self.key)
    }
}
