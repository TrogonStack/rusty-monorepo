use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use jsonwebtoken::jwk::Jwk;
use jsonwebtoken::{Algorithm, EncodingKey};
use rcgen::{KeyPair, PKCS_ECDSA_P256_SHA256};
use serde_json::json;

use super::proof_key;

#[test]
fn only_an_unambiguous_public_verification_key_is_eligible() {
    let pair = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).expect("generate key");
    let signing = EncodingKey::from_ec_der(&pair.serialize_der());
    let public = Jwk::from_encoding_key(&signing, Algorithm::ES256).expect("export key");
    let mut header = json!({"typ":"dpop+jwt","alg":"ES256","jwk":public});
    let eligible = |raw: &str| proof_key(&format!("{}..", URL_SAFE_NO_PAD.encode(raw))).is_some();
    assert!(eligible(&header.to_string()), "generated public key");
    header["jwk"]["use"] = json!("sig");
    header["jwk"]["key_ops"] = json!(["verify"]);
    let valid = header.to_string();
    assert!(eligible(&valid), "signature verification metadata");
    for (name, value) in [
        ("d", json!(null)),
        ("k", json!(null)),
        ("key_ops", json!(["sign"])),
        ("alg", json!("ES384")),
        ("use", json!("enc")),
        ("crv", json!("P-384")),
        ("x", json!("AA")),
        ("y", json!("AA")),
    ] {
        let mut wrong = header.clone();
        wrong["jwk"][name] = value;
        assert!(!eligible(&wrong.to_string()), "must reject {name}");
    }
    assert!(
        !eligible(&valid.replace("\"typ\":", "\"typ\":\"dpop+jwt\",\"typ\":")),
        "duplicate typ"
    );
    assert!(
        !eligible(&valid.replace("\"x\":", "\"x\":\"AA\",\"x\":")),
        "duplicate coordinate"
    );
    header["alg"] = json!("HS256");
    assert!(!eligible(&header.to_string()), "only ES256 is accepted");
}
