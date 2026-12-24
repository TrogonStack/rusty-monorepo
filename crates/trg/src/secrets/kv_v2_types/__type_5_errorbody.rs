#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// The body behind any refusal.
///
/// Present but empty on the `404` for a path that was never written, which is
/// the only thing separating a miss from a misconfigured mount.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ErrorBody {
    #[serde(default)]
    pub errors: Vec<String>,
}

impl ErrorBody {
    /// Pull the `errors` array out of a body, treating anything unparseable as
    /// carrying none. Only this array is ever surfaced: the rest of a body may
    /// hold secret material.
    pub fn of(body: &str) -> Vec<String> {
        serde_json::from_str::<Self>(body).unwrap_or_default().errors
    }
}
