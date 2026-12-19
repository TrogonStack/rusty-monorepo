mod support;

use std::num::NonZeroUsize;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use http::header::AUTHORIZATION;
use http::{HeaderMap, HeaderValue, Method, Uri};
use jsonwebtoken::jwk::{Jwk, ThumbprintHash};
use jsonwebtoken::{encode, get_current_timestamp, Algorithm, EncodingKey, Header};
use rcgen::{KeyPair, PKCS_ECDSA_P256_SHA256};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use trogon_claims_jwt::{DpopPrincipal, DpopVerifier, SigningAlgorithm};
use trogon_claims_middleware::{AuthenticationError, VerificationError};

use support::{claims, Issuer, Server};

const RESOURCE: &str = "https://api.example/documents/a";

struct Client {
    signing: EncodingKey,
    header: Header,
    thumbprint: String,
}

impl Client {
    fn new() -> Self {
        let pair = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).expect("generate signing key");
        let signing = EncodingKey::from_ec_der(&pair.serialize_der());
        let public = Jwk::from_encoding_key(&signing, Algorithm::ES256).expect("public key");
        let thumbprint = public.thumbprint(ThumbprintHash::SHA256).expect("thumbprint");
        let mut header = Header::new(Algorithm::ES256);
        header.typ = Some("dpop+jwt".into());
        header.jwk = Some(public);
        Self {
            signing,
            header,
            thumbprint,
        }
    }

    fn claims(&self) -> Value {
        let mut token = claims();
        token["cnf"] = json!({"jkt": self.thumbprint});
        token
    }

    fn headers(&self, issuer: &Issuer, token: &Value, edit: impl FnOnce(&mut Value)) -> HeaderMap {
        let signed = issuer.sign(token);
        let compact = signed[AUTHORIZATION]
            .to_str()
            .expect("ASCII")
            .strip_prefix("Bearer ")
            .expect("scheme");
        let mut proof = json!({
            "jti": "proof-id", "iat": get_current_timestamp(), "htm": "POST", "htu": RESOURCE,
            "ath": URL_SAFE_NO_PAD.encode(Sha256::digest(compact.as_bytes()))
        });
        edit(&mut proof);
        let mut headers = HeaderMap::new();
        let mut authorization = HeaderValue::from_str(&format!("DPoP {compact}")).expect("authorization");
        authorization.set_sensitive(true);
        headers.insert(AUTHORIZATION, authorization);
        let mut proof =
            HeaderValue::from_str(&encode(&self.header, &proof, &self.signing).expect("proof")).expect("header");
        proof.set_sensitive(true);
        headers.insert("dpop", proof);
        headers
    }
}

fn verifier(server: &Server) -> DpopVerifier {
    DpopVerifier::new(
        server.builder(SigningAlgorithm::Es256).build().expect("issuer"),
        NonZeroUsize::MIN,
    )
}

async fn verify(verifier: &DpopVerifier, headers: &HeaderMap) -> Result<DpopPrincipal, VerificationError> {
    let target: Uri = "https://API.example:443/documents/a?view=full".parse().expect("URI");
    verifier.verify(&Method::POST, &target, headers).await
}

async fn reject(verifier: &DpopVerifier, headers: &HeaderMap) {
    assert_eq!(
        verify(verifier, headers).await.expect_err("must reject"),
        VerificationError::Invalid,
        "invalid credentials must be distinguished from temporary service failure"
    );
}

#[tokio::test]
async fn concurrent_requests_consume_one_proof_and_capacity_cannot_evict_it() {
    let issuer = Issuer::new("issuer");
    let server = Server::new(&issuer.body()).await;
    let verifier = verifier(&server);
    let client = Client::new();
    let token = client.claims();
    let headers = client.headers(&issuer, &token, |_| {});
    let (first, second) = tokio::join!(verify(&verifier, &headers), verify(&verifier, &headers));
    let principal = match (first, second) {
        (Ok(caller), Err(VerificationError::Invalid)) | (Err(VerificationError::Invalid), Ok(caller)) => caller,
        _ => panic!("only one concurrent request can claim this proof"),
    };
    assert_eq!(principal.binding().thumbprint(), client.thumbprint);
    assert_eq!(principal.name(), Some("reader"));
    assert_eq!(server.calls(), 1);
    let fresh = client.headers(&issuer, &token, |proof| proof["jti"] = json!("fresh"));
    assert_eq!(
        verify(&verifier, &fresh).await.expect_err("cache full"),
        VerificationError::Unavailable
    );
    reject(&verifier, &headers).await;
    let resigned = client.headers(&issuer, &token, |_| {});
    reject(&verifier, &resigned).await;
}

#[tokio::test]
async fn only_proofs_for_this_method_uri_access_token_and_time_are_accepted() {
    let issuer = Issuer::new("issuer");
    let server = Server::new(&issuer.body()).await;
    let verifier = verifier(&server);
    let client = Client::new();
    let token = client.claims();
    for (member, value) in [
        ("htm", json!("post")),
        ("htu", json!("https://api.example/documents/b")),
        ("htu", json!("https://other.example/documents/a")),
        ("htu", json!("https://api.example:8443/documents/a")),
        ("htu", json!("http://api.example/documents/a")),
        ("htu", json!("https://user@api.example/documents/a")),
        ("htu", json!("https://api.example/documents/a?view=full")),
        ("htu", json!("https://api.example/documents/a#section")),
        ("htu", json!("/documents/a")),
        ("ath", json!("different")),
        ("jti", json!("  ")),
        ("jti", json!("x".repeat(129))),
        ("iat", json!(get_current_timestamp() - 60)),
        ("iat", json!(get_current_timestamp() + 600)),
    ] {
        let headers = client.headers(&issuer, &token, |proof| proof[member] = value);
        reject(&verifier, &headers).await;
    }
    for member in ["ath", "htu", "htm", "jti", "iat"] {
        let headers = client.headers(&issuer, &token, |proof| {
            proof.as_object_mut().expect("object").remove(member);
        });
        reject(&verifier, &headers).await;
    }
    let positional = client.headers(&issuer, &token, |proof| {
        *proof = json!([proof["htm"], proof["htu"], proof["ath"], proof["iat"], proof["jti"]]);
    });
    reject(&verifier, &positional).await;
    let headers = client.headers(&issuer, &token, |_| {});
    let uri = RESOURCE.parse().expect("URI");
    let wrong_method = verifier.verify(&Method::GET, &uri, &headers).await;
    assert_eq!(wrong_method.expect_err("method"), VerificationError::Invalid);
    verify(&verifier, &headers)
        .await
        .expect("only the valid request may consume the ID");
}

#[tokio::test]
async fn a_bound_token_cannot_switch_schemes_or_add_a_second_confirmation() {
    let issuer = Issuer::new("issuer");
    let server = Server::new(&issuer.body()).await;
    let verifier = verifier(&server);
    let client = Client::new();
    let token = client.claims();
    let headers = client.headers(&issuer, &token, |_| {});
    let bearer = server.auth();
    assert_eq!(
        bearer.authenticate(&headers).await.expect_err("DPoP scheme"),
        AuthenticationError::Invalid
    );
    let signed = issuer.sign(&token);
    assert_eq!(
        bearer.authenticate(&signed).await.expect_err("bound bearer"),
        AuthenticationError::Invalid
    );
    let mut downgraded = headers.clone();
    downgraded.insert(AUTHORIZATION, signed[AUTHORIZATION].clone());
    reject(&verifier, &downgraded).await;
    for name in ["authorization", "dpop"] {
        let mut duplicate = headers.clone();
        duplicate.append(name, headers[name].clone());
        reject(&verifier, &duplicate).await;
        duplicate.remove(name);
        reject(&verifier, &duplicate).await;
    }
    let mut mixed = client.claims();
    mixed["cnf"]["x5t#S256"] = json!("another-key");
    let mut expired = client.claims();
    expired["exp"] = json!(get_current_timestamp());
    let mut wrong_audience = client.claims();
    wrong_audience["aud"] = json!("another-service");
    for invalid in [claims(), Client::new().claims(), mixed, expired, wrong_audience] {
        reject(&verifier, &client.headers(&issuer, &invalid, |_| {})).await;
    }
    let wrong_issuer_key = Issuer::new("issuer");
    reject(&verifier, &client.headers(&wrong_issuer_key, &token, |_| {})).await;
    verify(&verifier, &headers)
        .await
        .expect("valid sender-constrained request");
}

#[tokio::test]
async fn invalid_proof_keys_types_and_signatures_do_not_trigger_a_key_fetch() {
    let issuer = Issuer::new("issuer");
    let server = Server::new(&issuer.body()).await;
    let verifier = verifier(&server);
    let mut client = Client::new();
    let token = client.claims();
    let original = client.header.clone();
    client.header.jku = Some("https://other.example".into());
    reject(&verifier, &client.headers(&issuer, &token, |_| {})).await;
    client.header = original.clone();
    client.header.typ = Some("at+jwt".into());
    reject(&verifier, &client.headers(&issuer, &token, |_| {})).await;
    client.header = original.clone();
    client.header.jwk = None;
    reject(&verifier, &client.headers(&issuer, &token, |_| {})).await;
    client.header = original;
    client.signing = Client::new().signing;
    reject(&verifier, &client.headers(&issuer, &token, |_| {})).await;
    assert_eq!(server.calls(), 0);
}

#[tokio::test]
async fn issuer_failure_is_unavailability_and_does_not_reserve_the_proof() {
    let issuer = Issuer::new("issuer");
    let server = Server::new(&issuer.body()).await;
    let client = Client::new();
    let headers = client.headers(&issuer, &client.claims(), |_| {});
    let issuer_verifier = server
        .builder(SigningAlgorithm::Es256)
        .refresh_interval(std::time::Duration::from_nanos(1))
        .build()
        .expect("issuer");
    let verifier = DpopVerifier::new(issuer_verifier, NonZeroUsize::MIN);
    server.respond("HTTP/1.1 503 Unavailable\r\nContent-Length: 0\r\n\r\n".into());
    assert_eq!(
        verify(&verifier, &headers).await.expect_err("issuer offline"),
        VerificationError::Unavailable
    );
    server.rotate(&issuer.body());
    verify(&verifier, &headers).await.expect("issuer restored");
}
