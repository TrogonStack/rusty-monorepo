#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// One `[secrets.mirrors.<name>]` table as the file spelled it.
///
/// The source is the inline table a var is written as, so a value is
/// addressed here exactly as it is anywhere else in the config. A target is
/// that same table, or a Transit key addressed the way a signer addresses one.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct MirrorConfig {
    pub source: RawSecretVar,
    pub targets: Vec<RawMirrorTarget>,
}
