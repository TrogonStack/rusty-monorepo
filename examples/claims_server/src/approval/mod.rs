//! Direct and delegated approval with SpiceDB and a PostgreSQL outbox.

mod directory;
#[cfg(feature = "live")]
mod dpop;
mod handlers;
#[cfg(feature = "jetstream")]
pub mod jetstream;
pub mod outbox;

use std::fmt::Write;
use std::sync::Arc;

use sha2::{Digest, Sha256};
use sqlx::PgPool;
use thiserror::Error;
use trogon_claims::{
    object_type, relation_name, ActorIssuer, ActorKey, AnyBinding, AuthenticatedPrincipal, BindingState, CheckRequest,
    CurrentActor, Delegated, Direct, DynamicClaims, ObjectId, ObjectReference, Refined, SubjectReference, Unclassified,
    ValueObjectError,
};
use trogon_claims_authorization::{AuthorizationError, Policy};
use trogon_claims_spicedb::{SpiceDb, SpiceDbError};

pub use self::directory::{Directory, DirectoryError, InMemoryDirectory};
#[cfg(feature = "live")]
pub use self::dpop::dpop_routes;
pub use self::handlers::{routes, routes_with_directory};
use self::outbox::{Actor, ApprovalError};

type DirectCaller<B = AnyBinding> = AuthenticatedPrincipal<DynamicClaims, Refined<Unclassified, Direct, B>>;
type DelegatedCaller = AuthenticatedPrincipal<DynamicClaims, Refined<Unclassified, Delegated>>;

#[derive(Debug, Error)]
enum RequestError {
    #[error("invalid document ID")]
    Invalid(#[from] ValueObjectError),
    #[error("approval denied")]
    Denied,
    #[error("permission check failed")]
    Check(#[source] AuthorizationError<SpiceDbError>),
    #[error("document approval failed")]
    Approval(#[from] ApprovalError),
}

fn service_id(directory: &dyn Directory, key: &ActorKey) -> Option<ObjectId> {
    let ActorIssuer::Stated(_) = key.issuer() else {
        return None;
    };
    directory.service(key)
}

/// Newest first, bounded by the verified actor chain. These IDs are audit-only.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ActorHistory(Vec<String>);

impl ActorHistory {
    fn resolve(directory: &dyn Directory, current: &CurrentActor) -> Self {
        Self(
            current
                .prior_actors()
                .map(|prior| historical_subject(directory, prior.key()))
                .collect(),
        )
    }
}

fn historical_subject(directory: &dyn Directory, key: &ActorKey) -> String {
    if let Some(id) = service_id(directory, key) {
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
    let mut audit_id = String::with_capacity("unmapped:".len() + digest.len() * 2);
    audit_id.push_str("unmapped:");
    for byte in digest {
        write!(&mut audit_id, "{byte:02x}").expect("writing to String never fails");
    }
    audit_id
}

#[derive(Clone)]
struct Approvals {
    permissions: SpiceDb,
    pool: PgPool,
    directory: Arc<dyn Directory>,
}

impl Approvals {
    fn new(permissions: SpiceDb, pool: PgPool, directory: impl Directory) -> Self {
        Self {
            permissions,
            pool,
            directory: Arc::new(directory),
        }
    }

    async fn approve_direct(&self, caller: DirectCaller<impl BindingState>, id: &str) -> Result<(), RequestError> {
        let actor = Actor::User {
            id: self.directory.account(caller.key()).ok_or(RequestError::Denied)?,
        };
        self.approve(actor, id).await
    }

    fn delegated(&self, caller: DelegatedCaller) -> Result<Actor, RequestError> {
        let current = caller.current_actor();
        let directory = self.directory.as_ref();
        Ok(Actor::OnBehalfOf {
            service: service_id(directory, current.key()).ok_or(RequestError::Denied)?,
            user: directory.account(caller.key()).ok_or(RequestError::Denied)?,
            history: ActorHistory::resolve(directory, current),
        })
    }

    async fn require(&self, policy: &Policy<CheckRequest>) -> Result<(), RequestError> {
        match policy.authorize(&self.permissions).await {
            Ok(_) => Ok(()),
            Err(AuthorizationError::Denied | AuthorizationError::Conditional) => Err(RequestError::Denied),
            Err(error) => Err(RequestError::Check(error)),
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
        let mut policy = Policy::require(review);
        if let Actor::OnBehalfOf { service, user, .. } = &actor {
            let agent = SubjectReference::new(object_type!("service"), service.clone());
            let delegation = CheckRequest::new(
                ObjectReference::new(object_type!("user"), user.clone()),
                relation_name!("act_as"),
                &agent,
                None,
            );
            policy = policy.and(delegation);
        }
        // Refuse unauthorized requests before any lookup can reveal document state.
        self.require(&policy).await?;
        let locked = outbox::lock(&self.pool, &document).await?;
        // Authorize at a fresh revision after lock acquisition. Later revocations
        // can race the commit because SpiceDB and PostgreSQL transact separately.
        self.require(&policy).await?;
        locked.approve(&actor).await?;
        Ok(())
    }
}
