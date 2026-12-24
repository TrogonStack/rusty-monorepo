#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// The number of one Secret Manager version, as `versions add` reports it.
#[derive(Clone, PartialEq, Eq)]
pub struct GcpVersion(pub(super) String);

impl GcpVersion {
    /// The version out of `projects/<n>/secrets/<id>/versions/<v>`. Only a
    /// run of digits is taken, since the value goes to `gcloud` as an argument.
    pub(super) fn from_resource_name(name: &str) -> Option<Self> {
        let number = name.rsplit('/').next()?;
        (!number.is_empty() && number.bytes().all(|b| b.is_ascii_digit())).then(|| Self(number.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for GcpVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "GcpVersion({:?})", self.0)
    }
}
