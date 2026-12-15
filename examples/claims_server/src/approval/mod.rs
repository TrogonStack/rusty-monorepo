//! Direct and delegated approval with SpiceDB and a PostgreSQL outbox.

mod directory;
mod handlers;
#[cfg(feature = "jetstream")]
pub mod jetstream;
pub mod outbox;

use sha2::{Digest, Sha256};
use sqlx::PgPool;
use thiserror::Error;
use trogon_claims::{
    object_id, object_type, relation_name, ActorIssuer, ActorKey, AuthenticatedPrincipal, CheckOutcome, CheckRequest,
    CurrentActor, Delegated, Direct, DynamicClaims, ObjectId, ObjectReference, PrincipalKey, Refined, SubjectReference,
    Unclassified, ValueObjectError,
};
use trogon_claims_spicedb::{Consistency, Decision, SpiceDb, SpiceDbError};

pub use self::directory::{Directory, DirectoryError, InMemoryDirectory};
pub use self::handlers::routes;
use self::outbox::{Actor, ApprovalError};

type DirectCaller = AuthenticatedPrincipal<DynamicClaims, Refined<Unclassified, Direct>>;
type DelegatedCaller = AuthenticatedPrincipal<DynamicClaims, Refined<Unclassified, Delegated>>;

#[derive(Debug, Error)]
enum RequestError {
    #[error("invalid document ID")]
    Invalid(#[from] ValueObjectError),
    #[error("approval denied")]
    Denied,
    #[error("permission check failed")]
    Check(#[from] SpiceDbError),
    #[error("document approval failed")]
    Approval(#[from] ApprovalError),
}

// This fixture stands in for the application's issuer-scoped account directory.
fn account(key: &PrincipalKey) -> Result<ObjectId, RequestError> {
    match (key.issuer().as_str(), key.sub().as_str()) {
        ("https://issuer.example", "account-a") => Ok(object_id!("alice")),
        ("https://issuer.example", "account-b") => Ok(object_id!("bob")),
        _ => Err(RequestError::Denied),
    }
}

fn direct(caller: DirectCaller) -> Result<Actor, RequestError> {
    Ok(Actor::User {
        id: account(caller.key())?,
    })
}

fn service_id(key: &ActorKey) -> Option<ObjectId> {
    let ActorIssuer::Stated(issuer) = key.issuer() else {
        return None;
    };
    if issuer.as_str() != "https://services.example" {
        return None;
    }
    match key {
        ActorKey::Subject { sub, .. } if sub.as_str() == "app-1" => Some(object_id!("assistant")),
        ActorKey::Subject { sub, .. } if sub.as_str() == "app-2" => Some(object_id!("other-service")),
        ActorKey::Subject { sub, .. } if sub.as_str() == "app-3" => Some(object_id!("workflow")),
        ActorKey::Client { client_id, .. } if client_id.as_str() == "assistant-client" => Some(object_id!("assistant")),
        _ => None,
    }
}

/// Newest first, bounded by the verified actor chain. These IDs are audit-only.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ActorHistory(Vec<String>);

impl From<&CurrentActor> for ActorHistory {
    fn from(current: &CurrentActor) -> Self {
        Self(
            current
                .prior_actors()
                .map(|prior| historical_subject(prior.key()))
                .collect(),
        )
    }
}

fn historical_subject(key: &ActorKey) -> String {
    if let Some(id) = service_id(key) {
        return id.into_string();
    }

    // A retired service must neither block approval nor leak raw identity fields.
    let issuer = key.issuer().resolved().map_or("", |iss| iss.as_str());
    let (kind, id) = match key {
        ActorKey::Subject { sub, .. } => ("sub", sub.as_str()),
        ActorKey::Client { client_id, .. } => ("client_id", client_id.as_str()),
    };
    let digest = Sha256::new()
        .chain_update(kind)
        .chain_update((issuer.len() as u64).to_be_bytes())
        .chain_update(issuer)
        .chain_update(id)
        .finalize();
    format!("unmapped:{digest:x}")
}

fn delegated(caller: DelegatedCaller) -> Result<Actor, RequestError> {
    let current = caller.current_actor();
    Ok(Actor::OnBehalfOf {
        service: service_id(current.key()).ok_or(RequestError::Denied)?,
        user: account(caller.key())?,
        history: ActorHistory::from(current),
    })
}

#[derive(Clone)]
struct Approvals {
    permissions: SpiceDb,
    pool: PgPool,
}

impl Approvals {
    async fn require(&self, request: CheckRequest, consistency: Consistency) -> Result<Decision, RequestError> {
        let decision = self.permissions.check(&request, consistency).await?;
        match decision.outcome() {
            CheckOutcome::HasPermission => Ok(decision),
            CheckOutcome::NoPermission | CheckOutcome::Conditional { .. } => Err(RequestError::Denied),
        }
    }

    async fn approve(&self, actor: Actor, id: &str) -> Result<(), RequestError> {
        let document = ObjectId::try_new(id.to_owned())?;
        let reviewer = SubjectReference::new(object_type!("user"), actor.user().clone());
        let review = CheckRequest::new(
            ObjectReference::new(object_type!("document"), document.clone()),
            relation_name!("approve"),
            &reviewer,
            None,
        );
        let grant = self.require(review, Consistency::FullyConsistent).await?;
        if let Actor::OnBehalfOf { service, user, .. } = &actor {
            let agent = SubjectReference::new(object_type!("service"), service.clone());
            let delegation = CheckRequest::new(
                ObjectReference::new(object_type!("user"), user.clone()),
                relation_name!("act_as"),
                &agent,
                None,
            );
            // Both grants must hold at the same SpiceDB revision.
            let revision = Consistency::AtExactSnapshot(grant.checked_at().clone());
            let _delegation = self.require(delegation, revision).await?;
        }
        outbox::approve(&self.pool, &document, &actor).await?;
        Ok(())
    }
}
