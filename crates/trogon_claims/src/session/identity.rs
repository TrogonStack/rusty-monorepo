use std::collections::HashSet;

use serde::{de, ser, Deserialize, Serialize};

use super::actor::Actor;
use super::binding::Constraint;
use crate::authentication_context::AuthenticationContext;
use crate::authentication_method::AuthenticationMethod;
use crate::authentication_type::AuthenticationType;
use crate::claim::Claim;
use crate::claim_text::ClaimText;
use crate::claim_type::ClaimType;
use crate::dynamic_claims::ClaimShape;
use crate::identity::Identity;
use crate::identity_builder::IdentityBuilder;
use crate::issuer::Issuer;
use crate::name_claim_type::NameClaimType;
use crate::numeric_date::NumericDate;
use crate::role_claim_type::RoleClaimType;
use crate::well_known_claim::WellKnownClaim;

#[derive(Serialize, Deserialize)]
pub(super) enum IdentityRecord {
    Anonymous,
    Authenticated(Box<Assertions>),
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Assertions {
    authentication_type: AuthenticationType,
    name_claim_type: ClaimType,
    role_claim_type: ClaimType,
    issuer: Issuer,
    claims: Vec<Claim>,
    unprojected: Vec<ClaimType>,
    source_shapes: Vec<(ClaimType, ClaimShape)>,
    actors: Vec<Actor>,
    may_act: Option<Actor>,
    binding: Constraint,
    acr: Option<String>,
    amr: Vec<String>,
    auth_time: Option<(i64, u32)>,
}

impl IdentityRecord {
    pub(super) fn capture<E: ser::Error>(identity: &Identity) -> Result<Self, E> {
        let Identity::Authenticated(identity) = identity else {
            return Ok(Self::Anonymous);
        };
        let context = identity.context();
        Ok(Self::Authenticated(Box::new(Assertions {
            authentication_type: identity.authentication_type().clone(),
            name_claim_type: identity.name_claim_type().claim_type().clone(),
            role_claim_type: identity.role_claim_type().claim_type().clone(),
            issuer: identity.key().issuer().clone(),
            claims: identity.claims().claims().to_vec(),
            unprojected: identity.claims().unprojected().to_vec(),
            source_shapes: identity.claims().source_shapes.clone(),
            actors: identity.actor().map(|actor| Actor::chain(actor)).unwrap_or_default(),
            may_act: identity.may_act().map(Actor::from),
            binding: Constraint::capture(identity.binding())?,
            acr: context.acr().map(ToString::to_string),
            amr: context.amr().iter().map(|method| method.as_str().to_owned()).collect(),
            auth_time: context.auth_time().map(|time| (time.secs(), time.nanos())),
        })))
    }

    pub(super) fn restore<E: de::Error>(self) -> Result<Identity, E> {
        let Self::Authenticated(record) = self else {
            return Ok(Identity::Anonymous);
        };
        record.validate_projection::<E>()?;
        let context = AuthenticationContext::new(
            record.acr.map(ClaimText::from),
            record.amr.into_iter().map(AuthenticationMethod::from_value).collect(),
            record
                .auth_time
                .map(|(s, n)| NumericDate::try_new(s, n))
                .transpose()
                .map_err(E::custom)?,
        );
        let mut builder = IdentityBuilder::new(
            record.authentication_type,
            NameClaimType::new(record.name_claim_type),
            RoleClaimType::new(record.role_claim_type),
        )
        .with_default_issuer(record.issuer.clone())
        .with_claims(record.claims)
        .context(context)
        .binding(record.binding.restore()?);
        if let Some(actor) = Actor::restore_chain(record.actors)? {
            builder = builder.actor(actor);
        }
        if let Some(eligible) = record.may_act {
            builder = builder.may_act(eligible.restore_eligibility()?);
        }
        let identity = builder.try_build().map_err(E::custom)?;
        if !identity
            .as_authenticated()
            .is_some_and(|i| i.key().issuer() == &record.issuer)
        {
            return Err(E::custom("inconsistent session issuer"));
        }
        Ok(identity.restore_projection(record.unprojected, record.source_shapes))
    }
}

impl Assertions {
    fn validate_projection<E: de::Error>(&self) -> Result<(), E> {
        let mut names = HashSet::new();
        for (name, shape) in &self.source_shapes {
            if !names.insert(name) {
                return Err(E::custom("duplicate claim shape"));
            }
            if matches!(name.well_known(), Some(WellKnownClaim::Iss | WellKnownClaim::Sub))
                && (*shape != ClaimShape::Scalar || !self.claims.iter().any(|claim| claim.claim_type() == name))
            {
                return Err(E::custom("invalid identity claim shape"));
            }
        }
        if !names.is_empty() && self.claims.iter().any(|claim| !names.contains(claim.claim_type())) {
            return Err(E::custom("missing claim shape"));
        }
        for name in &self.unprojected {
            if !names.remove(name) || matches!(name.well_known(), Some(WellKnownClaim::Iss | WellKnownClaim::Sub)) {
                return Err(E::custom("invalid unprojected claim"));
            }
        }
        Ok(())
    }
}
