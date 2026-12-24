#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// A secret declaration and the ones to try after it.
///
/// The primary is flattened in rather than nested, so it is written exactly as
/// a declaration without fallbacks is, and an entry of `fallbacks` is that
/// same plain declaration and so cannot carry a list of its own.
#[derive(Clone, Debug, Deserialize)]
#[serde(bound(deserialize = "S: Deserialize<'de>"))]
pub struct WithFallbacks<S> {
    #[serde(flatten)]
    pub primary: S,
    pub fallbacks: Vec<S>,
}
