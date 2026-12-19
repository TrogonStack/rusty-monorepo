use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use http::uri::Scheme;
use http::{Method, Uri};
use jsonwebtoken::jwk::{AlgorithmParameters, EllipticCurve, Jwk, ThumbprintHash};
use jsonwebtoken::{decode, Algorithm, DecodingKey, Validation};
use serde::Deserialize;
use serde_json::value::RawValue;
use sha2::{Digest, Sha256};
use trogon_claims::RawClaims;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Proof {
    htm: String,
    htu: String,
    ath: String,
    pub(super) iat: i64,
    pub(super) jti: String,
}

impl Proof {
    pub(super) fn verify(compact: &str, method: &Method, target: &Uri, token: &str) -> Option<(Self, String)> {
        let public = proof_key(compact)?;
        let key = DecodingKey::from_jwk(&public).ok()?;
        let mut validation = Validation::new(Algorithm::ES256);
        // DPoP proofs carry iat instead of exp. ReplayWindow checks it after the JWKS lookup.
        validation.required_spec_claims.clear();
        validation.validate_exp = false;
        let payload = decode::<Box<RawValue>>(compact, &key, &validation).ok()?.claims;
        // Serde also accepts positional arrays for derived structs. A JWT claims set is an object.
        if !payload.get().starts_with('{') {
            return None;
        }
        let proof: Self = serde_json::from_str(payload.get()).ok()?;
        if proof.htm != method.as_str()
            || !matches_target(&proof.htu, target)
            || proof.ath != URL_SAFE_NO_PAD.encode(Sha256::digest(token.as_bytes()))
            || proof.jti.trim().is_empty()
            || proof.jti.len() > 128
        {
            return None;
        }
        Some((proof, public.thumbprint(ThumbprintHash::SHA256).ok()?))
    }
}

fn proof_key(compact: &str) -> Option<Jwk> {
    let (segment, _) = compact.split_once('.')?;
    let header = RawClaims::from_slice(&URL_SAFE_NO_PAD.decode(segment).ok()?).ok()?;
    if header.len() != 3
        || header.get_named("typ")?.as_string()? != "dpop+jwt"
        || header.get_named("alg")?.as_string()? != "ES256"
    {
        return None;
    }
    // Inspect original JWK members before the JOSE library discards unrecognized fields.
    let raw = header.get_named("jwk")?;
    let members = RawClaims::from_object(raw).ok()?;
    for (name, value) in members.iter() {
        match name.as_str() {
            "kty" | "crv" | "x" | "y" => {}
            "kid" if !value.as_string()?.is_empty() => {}
            "alg" if value.as_string()? == "ES256" => {}
            "use" if value.as_string()? == "sig" => {}
            "key_ops" if matches!(value.as_array()?.as_slice(), [op] if op.as_string()? == "verify") => {}
            _ => return None,
        }
    }
    let public: Jwk = serde_json::from_str(raw.as_str()).ok()?;
    let AlgorithmParameters::EllipticCurve(ec) = &public.algorithm else {
        return None;
    };
    if ec.curve != EllipticCurve::P256
        || URL_SAFE_NO_PAD.decode(&ec.x).ok()?.len() != 32
        || URL_SAFE_NO_PAD.decode(&ec.y).ok()?.len() != 32
    {
        return None;
    }
    Some(public)
}

fn https_origin(uri: &Uri) -> Option<(&str, u16)> {
    let authority = uri.authority()?;
    let host = authority.host();
    if uri.scheme() != Some(&Scheme::HTTPS) || host.is_empty() || authority.as_str().contains('@') {
        return None;
    }
    let port = if host == authority.as_str() {
        443
    } else {
        authority.port_u16()?
    };
    Some((host, port))
}

fn matches_target(htu: &str, target: &Uri) -> bool {
    if htu.contains(['?', '#']) {
        return false;
    }
    let Ok(bound) = htu.parse::<Uri>() else {
        return false;
    };
    let (Some((request_host, request_port)), Some((proof_host, proof_port))) =
        (https_origin(target), https_origin(&bound))
    else {
        return false;
    };
    request_host.eq_ignore_ascii_case(proof_host) && request_port == proof_port && bound.path() == target.path()
}

#[cfg(test)]
#[path = "proof_tests.rs"]
mod tests;
