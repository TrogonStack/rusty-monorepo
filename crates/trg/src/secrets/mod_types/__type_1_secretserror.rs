#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, thiserror::Error)]
pub enum SecretsError {
    #[error("no secret stored at `{0}`")]
    NotFound(SecretPath),

    #[error("not authorized to read `{path}`: {cause}")]
    Unauthorized { path: SecretPath, cause: String },

    /// No credential to present, as opposed to one the backend refused.
    ///
    /// Carries no path because none is involved: nothing was addressed and
    /// nothing was denied. Reporting these as [`SecretsError::Unauthorized`]
    /// meant naming a path anyway, and the placeholder that went in sent the
    /// reader looking for a secret that does not exist.
    ///
    /// The remedy is appended here because most callers render an error as one
    /// line with nowhere else to put it. A report with a place of its own,
    /// like `trg doctor`, should match on the inner [`TokenError`] and use
    /// [`TokenError::remedy`] rather than this.
    #[error("{}; {}", cause.report(), cause.remedy())]
    Unauthenticated {
        #[from]
        cause: openbao::TokenError,
    },

    #[error("secrets backend unavailable: {0}")]
    Unavailable(String),

    #[error("secrets backend transport: {0}")]
    Transport(String),

    #[error("malformed payload at `{path}`: {cause}")]
    Malformed {
        path: SecretPath,
        cause: String,
        /// The exact text that failed to decode, when the backend has it
        /// handy. Lets a caller retry interpreting it under a different,
        /// older shape without a second round trip to the backend; `None`
        /// when the failure has no such text, such as failing to encode on
        /// write.
        ///
        /// Secret-wrapped because this is the payload itself, not a
        /// description of it: for a credential path it holds live tokens, and
        /// for any other path it holds that secret's values. `Display` for
        /// this error never renders it, but the derived `Debug` would, and
        /// this type reaches `Debug` through `VarFetchError` and `WireError`,
        /// as well as through `unwrap` and `expect` on any `Result` carrying
        /// it. [`SecretString`] keeps all of those redacted.
        raw: Option<SecretString>,
    },

    /// A 1Password item is addressed by vault and title rather than by a
    /// [`SecretPath`], so a bad answer about one cannot be reported as
    /// [`SecretsError::Malformed`] without inventing a path to blame.
    #[error("malformed response for 1Password item `{item}`: {cause}")]
    MalformedItem { item: OnePasswordItem, cause: String },

    /// A [`OnePasswordReference`] matched more than one field of that name in
    /// the item. 1Password does not require a field label to be unique,
    /// either within one section or across an item's sections, so this can
    /// happen with two fields sharing a section, two reachable through
    /// different sections that both satisfy what the reference names (or
    /// names none of), or two unsectioned fields sharing a label. Picking one
    /// arbitrarily risks silently returning the wrong secret, so this is
    /// surfaced instead. `candidates` lists the matches by address
    /// (`<section>/<field>`, or bare `<field>` when unsectioned) and never
    /// carries a value.
    #[error(
        "`{field}` in 1Password item `{item}` is ambiguous: {candidates}; name a section, or address the field by its id, to pick one"
    )]
    AmbiguousField {
        item: OnePasswordItem,
        field: String,
        candidates: String,
    },

    #[error("permission denied: {0}")]
    PermissionDenied(String),

    /// A value was to be written to a secret that does not exist.
    ///
    /// Kept apart from [`SecretsError::NotFound`], which says a read found
    /// nothing, because the remedy is not to write: `trg` adds versions and
    /// never creates the secret they belong to, since that is where
    /// replication, access and rotation are decided and something else owns
    /// those decisions.
    #[error(
        "secret `{secret}` does not exist in project `{project}`; `trg` adds versions and never creates the secret itself, so create it first, for example with Terraform"
    )]
    MissingContainer { project: String, secret: String },

    #[error("`{op}` is not supported by the `{kind}` backend")]
    Unsupported { kind: &'static str, op: &'static str },
}

impl SecretsError {
    /// A low-cardinality name for this failure, for `error.type`. Never
    /// carries the path, the payload or the backend's own message.
    pub fn error_type(&self) -> &'static str {
        match self {
            Self::NotFound(_) => "not_found",
            Self::Unauthorized { .. } => "unauthorized",
            Self::Unauthenticated { .. } => "unauthenticated",
            Self::Unavailable(_) => "unavailable",
            Self::Transport(_) => "transport",
            Self::Malformed { .. } => "malformed",
            Self::MalformedItem { .. } => "malformed_item",
            Self::AmbiguousField { .. } => "ambiguous_field",
            Self::PermissionDenied(_) => "permission_denied",
            Self::MissingContainer { .. } => "missing_container",
            Self::Unsupported { .. } => "unsupported",
        }
    }

    /// Whether a read that hit this may be retried against the next address of
    /// an opted-in fallback list.
    ///
    /// The line is between a backend that could not answer and one that
    /// answered with something that cannot be trusted. Being unreachable, not
    /// signed in, refused, or simply not holding the value are all the first
    /// kind: the next address is a different question to a different store.
    /// OpenBao answers an expired token and an ACL denial with the same status,
    /// so the two cannot be told apart and are treated alike. A payload that is
    /// there but will not decode, or a 1Password field that matches twice, are
    /// the second kind: moving on would paper over a store that is holding
    /// something wrong, or pick a secret by luck.
    pub fn allows_fallback(&self) -> bool {
        match self {
            Self::NotFound(_)
            | Self::Unauthorized { .. }
            | Self::Unauthenticated { .. }
            | Self::Unavailable(_)
            | Self::Transport(_)
            | Self::PermissionDenied(_)
            | Self::MissingContainer { .. } => true,
            Self::Malformed { .. }
            | Self::MalformedItem { .. }
            | Self::AmbiguousField { .. }
            | Self::Unsupported { .. } => false,
        }
    }
}
