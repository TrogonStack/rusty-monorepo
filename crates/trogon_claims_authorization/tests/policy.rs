use std::sync::atomic::{AtomicUsize, Ordering};

use trogon_claims_authorization::{AuthorizationError, Decision, Evaluator, Policy, Snapshot};

#[derive(Clone, Copy)]
enum Requirement {
    Grant(u64),
    Deny,
    MissingContext,
    Unavailable,
}

#[derive(Default)]
struct Permissions(AtomicUsize);

impl Evaluator<Requirement> for Permissions {
    type Revision = u64;
    type Error = std::io::ErrorKind;

    async fn evaluate(
        &self,
        requirement: &Requirement,
        snapshot: Snapshot<'_, Self::Revision>,
    ) -> Result<Decision<Self::Revision>, Self::Error> {
        let calls = self.0.fetch_add(1, Ordering::Relaxed);
        let expected = if calls == 0 {
            Snapshot::Fresh
        } else {
            Snapshot::Exact(&42)
        };
        assert_eq!(snapshot, expected, "every subsequent requirement pins the first grant");
        match requirement {
            Requirement::Grant(revision) => Ok(Decision::Granted(*revision)),
            Requirement::Deny => Ok(Decision::Denied),
            Requirement::MissingContext => Ok(Decision::Conditional),
            Requirement::Unavailable => Err(std::io::ErrorKind::TimedOut),
        }
    }
}

#[tokio::test]
async fn require_all_grants_at_one_revision() {
    let policy = Policy::require(Requirement::Grant(42));
    let permissions = Permissions::default();
    assert_eq!(policy.authorize(&permissions).await.expect("direct grant"), 42);
    assert_eq!(permissions.0.load(Ordering::Relaxed), 1, "one direct check");
    let delegated = policy.and(Requirement::Grant(42)).and(Requirement::Grant(42));
    let fresh = Permissions::default();
    assert_eq!(delegated.authorize(&fresh).await.expect("delegated grant"), 42);
    assert_eq!(fresh.0.load(Ordering::Relaxed), 3, "evaluate every requirement");
    assert!(
        matches!(
            delegated
                .and(Requirement::Grant(43))
                .authorize(&Permissions::default())
                .await,
            Err(AuthorizationError::RevisionMismatch)
        ),
        "a grant at a different revision cannot satisfy the policy"
    );
}

#[tokio::test]
async fn stop_on_denial_conditional_or_failure_at_any_position() {
    for refusal in [Requirement::Deny, Requirement::MissingContext, Requirement::Unavailable] {
        for count in [1, 2] {
            let policy = if count == 1 {
                Policy::require(refusal)
            } else {
                Policy::require(Requirement::Grant(42)).and(refusal)
            };
            let permissions = Permissions::default();
            let result = policy.and(Requirement::Grant(42)).authorize(&permissions).await;
            assert!(
                matches!(
                    (refusal, result),
                    (Requirement::Deny, Err(AuthorizationError::Denied))
                        | (Requirement::MissingContext, Err(AuthorizationError::Conditional))
                        | (
                            Requirement::Unavailable,
                            Err(AuthorizationError::Evaluation(std::io::ErrorKind::TimedOut))
                        )
                ),
                "only unconditional grants may satisfy the policy"
            );
            assert_eq!(permissions.0.load(Ordering::Relaxed), count, "short circuit on refusal");
        }
    }
}
