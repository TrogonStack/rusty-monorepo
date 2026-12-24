#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Whether the operator agreed to run a case's scaffold as themselves.
///
/// The script is author-supplied code that runs with the operator's own reach, so nothing
/// runs it on the strength of a manifest alone. Withholding is the default because the
/// answer has to be given by whoever is accountable for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScaffoldPermission {
    #[default]
    Withheld,
    Granted,
}

impl ScaffoldPermission {
    pub fn granted(allowed: bool) -> Self {
        if allowed {
            Self::Granted
        } else {
            Self::Withheld
        }
    }

    pub fn is_granted(self) -> bool {
        matches!(self, Self::Granted)
    }
}
