use std::future::Future;

use crate::{Decision, Snapshot};

/// A trusted source of decisions for requirements of type `R`.
///
/// Honor the requested snapshot or return an error. A revision must identify
/// the same state across all checks in a policy.
pub trait Evaluator<R> {
    type Revision: Eq;
    type Error;

    fn evaluate(
        &self,
        requirement: &R,
        snapshot: Snapshot<'_, Self::Revision>,
    ) -> impl Future<Output = Result<Decision<Self::Revision>, Self::Error>> + Send;
}
