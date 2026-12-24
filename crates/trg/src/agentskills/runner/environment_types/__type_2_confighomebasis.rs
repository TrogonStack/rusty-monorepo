#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// How a harness's config home was found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ConfigHomeBasis {
    /// The harness honours this environment variable, so the config home was named
    /// directly rather than derived.
    Variable { name: String },
    /// The harness has no override; the config home sits at a fixed name under `HOME`.
    HomeRelative,
}
