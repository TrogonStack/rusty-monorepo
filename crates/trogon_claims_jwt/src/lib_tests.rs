use jsonwebtoken::jwk::Jwk;
use jsonwebtoken::{encode, Algorithm, DecodingKey, EncodingKey, Header};
use rcgen::{KeyPair, PKCS_ECDSA_P256_SHA256};
use serde_json::value::RawValue;
use trogon_claims::{NameClaimType, NumericDate, RoleClaimType, WellKnownClaim};

use crate::{JwksConfig, JwksVerifier, SigningAlgorithm};

#[test]
fn signed_lifetime_includes_not_before_and_excludes_expiration() {
    let verifier = JwksVerifier::builder(JwksConfig {
        issuer: "https://issuer.example",
        audience: "documents",
        jwks_url: "https://issuer.example/keys",
        signing_algorithm: SigningAlgorithm::Es256,
        name_claim_type: NameClaimType::new(WellKnownClaim::Sub.into()),
        role_claim_type: RoleClaimType::new(WellKnownClaim::Roles.into()),
    })
    .build()
    .expect("verifier");
    let pair = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).expect("generate EC key");
    let signing = EncodingKey::from_ec_der(&pair.serialize_der());
    let public = Jwk::from_encoding_key(&signing, Algorithm::ES256).expect("public key");
    let key = DecodingKey::from_jwk(&public).expect("verification key");
    let mut header = Header::new(Algorithm::ES256);
    header.typ = Some("at+jwt".into());
    header.kid = Some("a".into());

    // Keep the signed decimals intact, including differences too small for f64.
    let payload = RawValue::from_string(
        r#"{"iss":"https://issuer.example","aud":"documents","sub":"reader",
            "nbf":2000000000.250000001,"exp":2000000000.750000001}"#
            .into(),
    )
    .expect("claims");
    let token = encode(&header, &payload, &signing).expect("signed JWT");
    for (nanos, accepted) in [
        (250_000_000, false),
        (250_000_001, true),
        (250_000_002, true),
        (750_000_000, true),
        (750_000_001, false),
        (750_000_002, false),
    ] {
        let now = NumericDate::try_new(2_000_000_000, nanos).expect("clock");
        assert_eq!(
            verifier.principal(&token, &key, || Some(now)).is_some(),
            accepted,
            "nanoseconds {nanos}"
        );
    }
}
