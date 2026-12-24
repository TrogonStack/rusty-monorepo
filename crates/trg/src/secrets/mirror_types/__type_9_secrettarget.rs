#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// A Secret Manager secret that receives a new version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SecretTarget {
    pub(super) var: SecretVar,
    /// The project the backend writes into. Two backends may name one
    /// project under different accounts, so the backend name does not say
    /// which secret is written; this does.
    pub(super) project: GcpProject,
    pub(super) secret: GcpSecretId,
}
