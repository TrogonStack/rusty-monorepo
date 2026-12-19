/// No variant permits the operation. Keep evaluation failures separate from
/// policy refusals so applications can report an unavailable dependency.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum AuthorizationError<E> {
    #[error("permission denied")]
    Denied,
    #[error("permission requires additional evidence")]
    Conditional,
    #[error("permission checks returned different revisions")]
    RevisionMismatch,
    #[error("permission evaluation failed")]
    Evaluation(#[source] E),
}
