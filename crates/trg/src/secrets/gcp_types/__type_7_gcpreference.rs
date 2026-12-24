#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// One value's address in this backend: the secret whose latest version it is.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct GcpReference {
    pub(super) secret: GcpSecretId,
}

impl GcpReference {
    pub fn new(secret: GcpSecretId) -> Self {
        Self { secret }
    }

    pub fn secret(&self) -> &GcpSecretId {
        &self.secret
    }
}
