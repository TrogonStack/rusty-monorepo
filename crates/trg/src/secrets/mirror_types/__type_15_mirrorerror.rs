#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, thiserror::Error)]
pub enum MirrorError {
    #[error("could not read the source: {0}")]
    Source(#[from] VarFetchError),

    #[error("refusing to mirror an empty source value; a source that was emptied or never filled is the usual reason for one")]
    EmptySource,

    #[error("target backend `{name}`: {cause}")]
    TargetBackend {
        name: String,
        #[source]
        cause: Box<BackendError>,
    },

    #[error("could not read the target: {0}")]
    TargetRead(#[source] SecretsError),

    #[error("could not write the target: {0}")]
    TargetWrite(#[source] SecretsError),

    #[error("the target did not read back what was written")]
    ReadbackMismatch,

    #[error("the source is not a key Transit can take: {0}")]
    SourceKey(#[source] SourceKeyError),

    #[error("target backend is of kind `{kind}`, but a Transit key needs an `openbao` backend (`{backend}`)")]
    TransitNeedsOpenbao { backend: String, kind: &'static str },

    #[error("the Transit key's public key could not be read: {0}")]
    TransitKey(#[source] TransitKeyError),

    #[error(
        "the Transit key holds a `{held}` key but the source is `{wanted}`, and a Transit key cannot change type; mirror into a new `transit_key` or delete this one"
    )]
    TransitTypeChange { held: String, wanted: &'static str },

    #[error(
        "the Transit key {}, so a new version of it would be a private key that can be taken back out of Transit; mirror into a new `transit_key` name instead",
        exposure(*exportable, *allow_plaintext_backup)
    )]
    TransitKeyExposed {
        exportable: bool,
        allow_plaintext_backup: bool,
    },

    #[error("the key could not be wrapped for Transit: {0}")]
    Wrap(#[source] WrapError),
}

impl MirrorError {
    /// A low-cardinality name for this failure, for `error.type`.
    pub fn error_type(&self) -> &'static str {
        match self {
            Self::Source(e) => e.error_type(),
            Self::EmptySource => "empty_source",
            Self::TargetBackend { .. } => "backend_config",
            Self::TargetRead(e) | Self::TargetWrite(e) => e.error_type(),
            Self::ReadbackMismatch => "readback_mismatch",
            Self::SourceKey(_) => "source_key",
            Self::TransitNeedsOpenbao { .. } => "backend_config",
            Self::TransitKey(_) => "transit_key",
            Self::TransitTypeChange { .. } => "transit_type_change",
            Self::TransitKeyExposed { .. } => "transit_key_exposed",
            Self::Wrap(_) => "wrap",
        }
    }
}
