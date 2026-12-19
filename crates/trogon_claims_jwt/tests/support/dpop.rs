use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use http::header::AUTHORIZATION;
use http::{HeaderMap, HeaderValue};
use jsonwebtoken::jwk::{Jwk, ThumbprintHash};
use jsonwebtoken::{encode, get_current_timestamp, Algorithm, EncodingKey, Header};
use rcgen::{KeyPair, PKCS_ECDSA_P256_SHA256};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::jwks::{claims, Issuer};

pub(super) struct Client<'a> {
    resource: &'a str,
    pub(super) signing: EncodingKey,
    pub(super) header: Header,
    pub(super) thumbprint: String,
}

impl<'a> Client<'a> {
    pub(super) fn new(resource: &'a str) -> Self {
        let pair = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).expect("generate signing key");
        let signing = EncodingKey::from_ec_der(&pair.serialize_der());
        let public = Jwk::from_encoding_key(&signing, Algorithm::ES256).expect("public key");
        let thumbprint = public.thumbprint(ThumbprintHash::SHA256).expect("thumbprint");
        let mut header = Header::new(Algorithm::ES256);
        header.typ = Some("dpop+jwt".into());
        header.jwk = Some(public);
        Self {
            resource,
            signing,
            header,
            thumbprint,
        }
    }

    pub(super) fn claims(&self) -> Value {
        let mut token = claims();
        token["cnf"] = json!({"jkt": self.thumbprint});
        token
    }

    pub(super) fn headers(&self, issuer: &Issuer, token: &Value, edit: impl FnOnce(&mut Value)) -> HeaderMap {
        let signed = issuer.sign(token);
        let compact = signed[AUTHORIZATION]
            .to_str()
            .expect("ASCII")
            .strip_prefix("Bearer ")
            .expect("scheme");
        let mut proof = json!({
            "jti": "proof-id", "iat": get_current_timestamp(), "htm": "POST", "htu": self.resource,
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
