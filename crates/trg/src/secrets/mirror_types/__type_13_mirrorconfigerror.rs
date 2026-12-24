#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, thiserror::Error)]
pub enum MirrorConfigError {
    #[error("{0}")]
    Var(#[from] SecretVarError),

    #[error("`[secrets.mirrors.{name}]`: `targets` must name at least one target")]
    NoTargets { name: MirrorName },

    #[error(
        "`[secrets.mirrors.{name}]`: target backend `{backend}` is of kind `{kind}`, which `trg` only reads from; mirror into a `keychain`, `openbao` or `gcp_secret_manager` backend"
    )]
    TargetNotWritable {
        name: MirrorName,
        backend: String,
        kind: BackendKind,
    },

    #[error("`[secrets.mirrors.{name}]`: `{backend}` is not a declared secrets backend; declared: {declared}")]
    UndeclaredTransitBackend {
        name: MirrorName,
        backend: String,
        declared: String,
    },

    #[error(
        "`[secrets.mirrors.{name}]`: backend `{backend}` is of kind `{kind}`, but a Transit key needs an `openbao` backend"
    )]
    TransitNotOpenbao {
        name: MirrorName,
        backend: String,
        kind: BackendKind,
    },

    #[error(
        "`[secrets.mirrors.{name}]`: `{field}` must be made of [A-Za-z0-9._-] (`transit_mount` may nest with `/`), got `{value}`"
    )]
    TransitSegment {
        name: MirrorName,
        field: &'static str,
        value: String,
    },

    #[error("`[secrets.mirrors.{name}]`: the source and a target are the same address, {address}")]
    SameAddress { name: MirrorName, address: String },

    #[error(
        "`[secrets.mirrors.{name}]`: target key `{SOURCE_KEY}` is reserved for the reference to where the value came from"
    )]
    ReservedKey { name: MirrorName },

    #[error("`[secrets.mirrors.{name}]`: target {target} is listed more than once")]
    RepeatedTarget { name: MirrorName, target: String },

    #[error("`[secrets.mirrors.{name}]`: target {target} is already a target of `[secrets.mirrors.{first}]`")]
    DuplicateTarget {
        name: MirrorName,
        first: MirrorName,
        target: String,
    },

    #[error(
        "`[secrets.mirrors.{name}]`: path `{path}` in backend `{backend}` is also written by `[secrets.mirrors.{first}]` from a different source; the `{SOURCE_KEY}` key there records one origin, so mirrors sharing a path must share a source"
    )]
    ConflictingSource {
        name: MirrorName,
        first: MirrorName,
        backend: String,
        path: String,
    },
}
