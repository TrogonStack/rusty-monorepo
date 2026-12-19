#![doc = include_str!("../README.md")]

mod decision;
mod error;
mod evaluator;
mod snapshot;
#[cfg(feature = "spicedb")]
mod spicedb;

pub use decision::Decision;
pub use error::AuthorizationError;
pub use evaluator::Evaluator;
pub use snapshot::Snapshot;

/// A nonempty conjunction of requirements. Build it from trusted service policy.
#[must_use]
pub struct Policy<R> {
    first: R,
    additional: Vec<R>,
}

impl<R> Policy<R> {
    pub fn require(first: R) -> Self {
        Self {
            first,
            additional: Vec::new(),
        }
    }

    /// Require this check in addition to all previous checks.
    pub fn and(mut self, requirement: R) -> Self {
        self.additional.push(requirement);
        self
    }

    /// Return the authorized revision only if every requirement grants access
    /// there. Evaluation stops at the first refusal or failure.
    pub async fn authorize<E: Evaluator<R>>(&self, evaluator: &E) -> Result<E::Revision, AuthorizationError<E::Error>> {
        let revision = evaluator
            .evaluate(&self.first, Snapshot::Fresh)
            .await
            .map_err(AuthorizationError::Evaluation)?
            .require_grant()?;
        for requirement in &self.additional {
            let checked = evaluator
                .evaluate(requirement, Snapshot::Exact(&revision))
                .await
                .map_err(AuthorizationError::Evaluation)?
                .require_grant()?;
            if checked != revision {
                return Err(AuthorizationError::RevisionMismatch);
            }
        }
        Ok(revision)
    }
}
