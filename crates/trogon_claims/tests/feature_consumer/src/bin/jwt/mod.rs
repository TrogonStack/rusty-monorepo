use jsonwebtoken::{decode, encode, Algorithm, DecodingKey, EncodingKey, Header, Validation};
use serde_json::value::RawValue;
use trogon_claims::{ingest::jwt_payload_from_json, IngestError, RawClaims};

pub(super) fn handoff(json: &str) -> Result<RawClaims, IngestError> {
    let mut key = [0; 32];
    getrandom::fill(&mut key).unwrap();
    let payload: &RawValue = serde_json::from_str(json).unwrap();
    let compact = encode(&Header::default(), &payload, &EncodingKey::from_secret(&key)).unwrap();
    let mut validation = Validation::new(Algorithm::HS256);
    validation.set_audience(&["reader-api"]);
    let token = decode::<Box<RawValue>>(compact, &DecodingKey::from_secret(&key), &validation).unwrap();
    jwt_payload_from_json(&token.claims)
}
