#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// A mirror whose sides have been checked against the declared backends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mirror {
    pub(super) name: MirrorName,
    pub(super) source: SecretVar,
    pub(super) targets: Vec<MirrorTarget>,
}

impl Mirror {
    pub fn name(&self) -> &MirrorName {
        &self.name
    }

    pub fn source(&self) -> &SecretVar {
        &self.source
    }

    pub fn targets(&self) -> &[MirrorTarget] {
        &self.targets
    }

    /// Where the value came from, as written into each target's `source` key.
    ///
    /// A 1Password reference already is a portable pointer. The other kinds
    /// are addressed by backend name, path and key, so the name is part of it.
    pub(super) fn source_reference(&self) -> String {
        match self.source.address() {
            SecretAddress::OnePassword(r) => r.to_string(),
            SecretAddress::Keychain(r) => format!("{}:{}#{}", self.source.backend(), r.path(), r.key()),
            SecretAddress::Openbao(r) => format!("{}:{}#{}", self.source.backend(), r.path(), r.key()),
            SecretAddress::GcpSecretManager(r) => format!("{}:{}", self.source.backend(), r.secret()),
        }
    }
}
