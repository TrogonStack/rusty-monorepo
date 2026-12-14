use serde::{de, Deserialize, Serialize};

use crate::actor_issuer::ActorIssuer;
use crate::actor_key::ActorKey;
use crate::authorized_actor::AuthorizedActor;
use crate::claim::Claim;
use crate::client_id::ClientId;
use crate::constants::MAX_ACTOR_DEPTH;
use crate::current_actor::CurrentActor;
use crate::issuer::Issuer;
use crate::prior_actor::PriorActor;
use crate::subject_id::SubjectId;

#[derive(Serialize, Deserialize)]
enum Source {
    Stated(Issuer),
    AssumedFromToken(Issuer),
    Unstated,
}

impl From<&ActorIssuer> for Source {
    fn from(value: &ActorIssuer) -> Self {
        match value {
            ActorIssuer::Stated(iss) => Self::Stated(iss.clone()),
            ActorIssuer::AssumedFromToken(iss) => Self::AssumedFromToken(iss.clone()),
            ActorIssuer::Unstated => Self::Unstated,
        }
    }
}

impl From<Source> for ActorIssuer {
    fn from(value: Source) -> Self {
        match value {
            Source::Stated(iss) => Self::Stated(iss),
            Source::AssumedFromToken(iss) => Self::AssumedFromToken(iss),
            Source::Unstated => Self::Unstated,
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Actor {
    issuer: Source,
    subject: Option<SubjectId>,
    client_id: Option<ClientId>,
    claims: Vec<Claim>,
}

impl Actor {
    fn from_key(key: &ActorKey, claims: &[Claim]) -> Self {
        Self {
            issuer: key.issuer().into(),
            subject: key.subject().cloned(),
            client_id: key.client_id().cloned(),
            claims: claims.to_vec(),
        }
    }

    pub(super) fn chain(current: &CurrentActor) -> Vec<Self> {
        std::iter::once(Self::from_key(current.key(), current.claims()))
            .chain(
                current
                    .prior_actors()
                    .map(|actor| Self::from_key(actor.key(), actor.claims())),
            )
            .collect()
    }

    fn parts<E: de::Error>(self) -> Result<(ActorKey, Vec<Claim>), E> {
        let issuer = self.issuer.into();
        let key = match (self.subject, self.client_id) {
            (Some(sub), None) => ActorKey::Subject { issuer, sub },
            (None, Some(client_id)) => ActorKey::Client { issuer, client_id },
            _ => return Err(E::custom("actor must have exactly one key")),
        };
        Ok((key, self.claims))
    }

    pub(super) fn restore_chain<E: de::Error>(actors: Vec<Self>) -> Result<Option<CurrentActor>, E> {
        if actors.len() > MAX_ACTOR_DEPTH {
            return Err(E::custom("actor chain exceeds maximum depth"));
        }
        let mut iter = actors.into_iter();
        let Some(current) = iter.next() else { return Ok(None) };
        let mut prior = None;
        for actor in iter.rev() {
            let (key, claims) = actor.parts::<E>()?;
            prior = Some(PriorActor::try_new(key, claims, prior).map_err(E::custom)?);
        }
        let (key, claims) = current.parts::<E>()?;
        CurrentActor::try_new(key, claims, prior).map(Some).map_err(E::custom)
    }

    pub(super) fn restore_eligibility<E: de::Error>(self) -> Result<AuthorizedActor, E> {
        AuthorizedActor::try_new(self.issuer.into(), self.subject, self.client_id, self.claims).map_err(E::custom)
    }
}

impl From<&AuthorizedActor> for Actor {
    fn from(actor: &AuthorizedActor) -> Self {
        Self {
            issuer: actor.issuer().into(),
            subject: actor.subject().cloned(),
            client_id: actor.client_id().cloned(),
            claims: actor.claims().to_vec(),
        }
    }
}
