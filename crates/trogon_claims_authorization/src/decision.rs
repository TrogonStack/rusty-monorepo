use crate::AuthorizationError;

/// The result of checking one requirement. Only a grant supplies a revision.
#[must_use]
pub enum Decision<V> {
    Granted(V),
    Denied,
    Conditional,
}

impl<V> Decision<V> {
    pub(crate) fn require_grant<E>(self) -> Result<V, AuthorizationError<E>> {
        match self {
            Self::Granted(revision) => Ok(revision),
            Self::Denied => Err(AuthorizationError::Denied),
            Self::Conditional => Err(AuthorizationError::Conditional),
        }
    }
}
