#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// The three ways a backend can be addressed, named apart from any value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Vocabulary {
    PathKey,
    Reference,
    Secret,
}

impl Vocabulary {
    /// What a backend of this kind is addressed with.
    pub fn of(kind: BackendKind) -> Self {
        match kind {
            BackendKind::Keychain | BackendKind::Openbao => Self::PathKey,
            BackendKind::OnePassword => Self::Reference,
            BackendKind::GcpSecretManager => Self::Secret,
        }
    }

    pub(super) fn spelled(self, site: &VarSite) -> &'static str {
        match (self, site) {
            (Self::PathKey, VarSite::Table { .. }) => "`path` and `key`",
            (Self::PathKey, VarSite::Flags) => "`--path` and `--key`",
            (Self::Reference, VarSite::Table { .. }) => "`ref`",
            (Self::Reference, VarSite::Flags) => "`--ref`",
            (Self::Secret, VarSite::Table { .. }) => "`secret`",
            (Self::Secret, VarSite::Flags) => "`--secret`",
        }
    }

    pub(super) fn fix(self, site: &VarSite, backend: &str) -> String {
        match (self, site) {
            (Self::PathKey, VarSite::Table { .. }) => {
                format!(r#"replace with: {{ backend = "{backend}", path = "...", key = "..." }}"#)
            }
            (Self::PathKey, VarSite::Flags) => "use instead: --path <path> --key <key>".to_string(),
            (Self::Reference, VarSite::Table { .. }) => {
                format!(r#"replace with: {{ backend = "{backend}", ref = "op://<vault>/<item>/<field>" }}"#)
            }
            (Self::Reference, VarSite::Flags) => r#"use instead: --ref "op://<vault>/<item>/<field>""#.to_string(),
            (Self::Secret, VarSite::Table { .. }) => {
                format!(r#"replace with: {{ backend = "{backend}", secret = "<secret-id>" }}"#)
            }
            (Self::Secret, VarSite::Flags) => "use instead: --secret <secret-id>".to_string(),
        }
    }
}
