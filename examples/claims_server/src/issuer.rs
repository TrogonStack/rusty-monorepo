//! Local demonstration only. The issuer and verifier share a fresh key for this run.

use std::time::{SystemTime, UNIX_EPOCH};

use jsonwebtoken::{decode, encode, Algorithm, DecodingKey, EncodingKey, Header, Validation};
use serde::Serialize;
use serde_json::value::RawValue;
use trogon_claims::ingest::jwt_payload_from_json;
use trogon_claims::{
    AuthenticationType, DynamicClaims, Identity, IngestProfile, NameClaimType, Principal, RoleClaimType, WellKnownClaim,
};
use trogon_claims_middleware::{BearerToken, BearerVerifier, VerificationError};

use super::DemoError;

#[derive(Serialize)]
struct Claims<'a> {
    iss: &'a str,
    sub: &'a str,
    aud: &'a str,
    tenant: &'a str,
    exp: u64,
    roles: [&'a str; 1],
}

pub struct Verifier {
    key: DecodingKey,
    validation: Validation,
    profile: IngestProfile,
}

pub struct Demo {
    pub verifier: Verifier,
    pub credentials: Credentials,
}

pub struct Credentials {
    pub accepted: String,
    pub collaborator: String,
    pub outsider: String,
    pub other_tenant: String,
    pub wrong_audience: String,
}

pub fn issue() -> Result<Demo, DemoError> {
    let mut key = [0; 32];
    getrandom::fill(&mut key)?;
    let issuer = "example-issuer";
    let audience = "example-service";
    let mut validation = Validation::new(Algorithm::HS256);
    validation.set_issuer(&[issuer]);
    validation.set_audience(&[audience]);
    validation.set_required_spec_claims(&["iss", "sub", "aud", "exp"]);
    validation.validate_nbf = true;
    validation.leeway = 0;
    let verifier = Verifier {
        key: DecodingKey::from_secret(&key)?,
        validation,
        profile: IngestProfile::new(
            AuthenticationType::try_new("jwt")?,
            NameClaimType::new(WellKnownClaim::Sub.into()),
            RoleClaimType::new(WellKnownClaim::Roles.into()),
        ),
    };
    let signing_key = EncodingKey::from_secret(&key)?;
    let exp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs() + 60;
    let sign = |sub, tenant, aud| {
        let claims = Claims {
            iss: issuer,
            sub,
            tenant,
            aud,
            exp,
            roles: ["member"],
        };
        encode(&Header::new(Algorithm::HS256), &claims, &signing_key)
    };
    Ok(Demo {
        verifier,
        credentials: Credentials {
            accepted: sign("reader", "blue", audience)?,
            collaborator: sign("editor", "blue", audience)?,
            outsider: sign("guest", "blue", audience)?,
            other_tenant: sign("reader", "green", audience)?,
            wrong_audience: sign("reader", "blue", "other-service")?,
        },
    })
}

impl Verifier {
    fn principal(&self, token: BearerToken<'_>) -> Result<Principal, DemoError> {
        let verified = decode::<Box<RawValue>>(token.expose_for_verification(), &self.key, &self.validation)?;
        let claims = jwt_payload_from_json(&verified.claims)?;
        Ok(Identity::<DynamicClaims>::ingest(&claims, &self.profile)?.into_principal())
    }
}

impl BearerVerifier for Verifier {
    type Claims = DynamicClaims;

    async fn verify(&self, token: BearerToken<'_>) -> Result<Principal, VerificationError> {
        match self.principal(token) {
            Ok(principal) => Ok(principal),
            // Keep token parser diagnostics private.
            Err(_) => Err(VerificationError::Invalid),
        }
    }
}
