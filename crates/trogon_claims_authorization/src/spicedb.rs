use trogon_claims::{CheckOutcome, CheckRequest};
use trogon_claims_spicedb::{Consistency, SpiceDb, SpiceDbError, ZedToken};

use crate::{Decision, Evaluator, Snapshot};

fn consistency(snapshot: Snapshot<'_, ZedToken>) -> Consistency {
    match snapshot {
        Snapshot::Fresh => Consistency::FullyConsistent,
        Snapshot::Exact(revision) => Consistency::AtExactSnapshot(revision.clone()),
    }
}

fn decision(outcome: &CheckOutcome, revision: &ZedToken) -> Decision<ZedToken> {
    match outcome {
        CheckOutcome::HasPermission => Decision::Granted(revision.clone()),
        CheckOutcome::NoPermission => Decision::Denied,
        CheckOutcome::Conditional { .. } => Decision::Conditional,
    }
}

impl Evaluator<CheckRequest> for SpiceDb {
    type Revision = ZedToken;
    type Error = SpiceDbError;

    async fn evaluate(
        &self,
        requirement: &CheckRequest,
        snapshot: Snapshot<'_, ZedToken>,
    ) -> Result<Decision<ZedToken>, SpiceDbError> {
        let result = self.check(requirement, consistency(snapshot)).await?;
        Ok(decision(result.outcome(), result.checked_at()))
    }
}

#[cfg(test)]
#[path = "spicedb_tests.rs"]
mod tests;
