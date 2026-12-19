use trogon_claims::CheckOutcome;
use trogon_claims_spicedb::{Consistency, ZedToken};

use super::{consistency, decision, Decision, Snapshot};

#[test]
fn only_a_grant_pins_the_following_checks_to_its_exact_revision() {
    assert!(
        matches!(consistency(Snapshot::Fresh), Consistency::FullyConsistent),
        "the initial check must see recent revocations"
    );
    let revision = ZedToken::try_new("first-grant").expect("revision");
    let Decision::Granted(grant) = decision(&CheckOutcome::HasPermission, &revision) else {
        panic!("unconditional permission must grant");
    };
    assert!(
        matches!(consistency(Snapshot::Exact(&grant)), Consistency::AtExactSnapshot(token) if token == revision),
        "a newer or cached snapshot could combine grants from different revisions"
    );
    assert!(
        matches!(decision(&CheckOutcome::NoPermission, &revision), Decision::Denied),
        "a denial cannot supply a grant"
    );
    let conditional = CheckOutcome::try_from_wire(3, ["region"]).expect("caveated permission");
    assert!(
        matches!(decision(&conditional, &revision), Decision::Conditional),
        "missing caveat inputs must prevent a grant"
    );
}
