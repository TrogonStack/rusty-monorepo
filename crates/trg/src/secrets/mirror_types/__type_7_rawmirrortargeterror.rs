#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RawMirrorTargetError {
    #[error(
        "a Transit target is `{{ backend, transit_key }}` with an optional `transit_mount`, and cannot also carry `path`, `key`, `ref` or `secret`"
    )]
    MixedTarget,

    #[error("a Transit target needs `transit_key`")]
    MissingTransitKey,

    #[error(transparent)]
    Address(#[from] AddressShapeError),
}
