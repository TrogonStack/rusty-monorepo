//! The SSHSIG signature format, from OpenSSH's PROTOCOL.sshsig.
//!
//! What is signed is not the file but a small structure naming the namespace
//! and the digest of the file, so a signature made for one purpose cannot be
//! replayed for another. The signature is then wrapped with the public key and
//! those same fields and armored, which is the form `ssh-keygen -Y verify`
//! and git read.

use sha2::{Digest, Sha256, Sha512};

use super::der;
use crate::config::signers::{put_string, PublicKey};
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine as _;

use super::constants::{
    ARMOR_BEGIN, ARMOR_COLUMNS, ARMOR_END, ED25519_SIGNATURE_LEN, RSA_SIGNATURE_TYPE, SIGNATURE_TYPE,
    SSHSIG_MAGIC as MAGIC, SSHSIG_VERSION as VERSION,
};

/// How the message is reduced before it is signed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HashAlgorithm {
    Sha256,
    #[default]
    Sha512,
}

impl HashAlgorithm {
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "sha256" => Some(Self::Sha256),
            "sha512" => Some(Self::Sha512),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Sha256 => "sha256",
            Self::Sha512 => "sha512",
        }
    }

    fn digest(self, message: &[u8]) -> Vec<u8> {
        match self {
            Self::Sha256 => Sha256::digest(message).to_vec(),
            Self::Sha512 => Sha512::digest(message).to_vec(),
        }
    }
}

#[path = "sshsig_types/__type_1_emptynamespaceerror.rs"]
mod __type_1_emptynamespaceerror;
pub use self::__type_1_emptynamespaceerror::EmptyNamespaceError;

#[path = "sshsig_types/__type_2_namespace.rs"]
mod __type_2_namespace;
pub use self::__type_2_namespace::Namespace;

#[path = "sshsig_types/__type_3_signaturelengtherror.rs"]
mod __type_3_signaturelengtherror;
pub use self::__type_3_signaturelengtherror::SignatureLengthError;

#[path = "sshsig_types/__type_4_signature.rs"]
mod __type_4_signature;
pub use self::__type_4_signature::Signature;

fn signature_type(key: &PublicKey) -> &'static str {
    match key {
        PublicKey::Ed25519(_) => SIGNATURE_TYPE,
        PublicKey::Rsa(_) => RSA_SIGNATURE_TYPE,
    }
}

/// Whether `signature` is `key`'s signature over `data`.
///
/// Used on what a remote signer returned, before it is written anywhere: a
/// signature that does not verify cannot be told apart from a forgery.
pub fn verify(key: &PublicKey, data: &[u8], signature: &Signature) -> bool {
    match key {
        PublicKey::Ed25519(bytes) => {
            aws_lc_rs::signature::UnparsedPublicKey::new(&aws_lc_rs::signature::ED25519, bytes)
                .verify(data, &signature.0)
                .is_ok()
        }
        PublicKey::Rsa(rsa) => aws_lc_rs::signature::UnparsedPublicKey::new(
            &aws_lc_rs::signature::RSA_PKCS1_2048_8192_SHA512,
            der::rsa_public_key(rsa),
        )
        .verify(data, &signature.0)
        .is_ok(),
    }
}

/// The bytes the signer must sign for `message`.
///
/// Ed25519 signs these directly, and RSA hashes them once as part of its
/// padding, so a Transit key is asked to sign them as they are.
pub fn signed_data(namespace: &Namespace, hash: HashAlgorithm, message: &[u8]) -> Vec<u8> {
    let mut out = Vec::from(&MAGIC[..]);
    put_string(&mut out, namespace.as_str().as_bytes());
    put_string(&mut out, b"");
    put_string(&mut out, hash.name().as_bytes());
    put_string(&mut out, &hash.digest(message));
    out
}

/// The armored signature `ssh-keygen -Y sign` writes to `<file>.sig`.
pub fn armor(key: &PublicKey, namespace: &Namespace, hash: HashAlgorithm, signature: &Signature) -> String {
    let mut inner = Vec::new();
    put_string(&mut inner, signature_type(key).as_bytes());
    put_string(&mut inner, &signature.0);

    let mut blob = Vec::from(&MAGIC[..]);
    blob.extend_from_slice(&VERSION.to_be_bytes());
    put_string(&mut blob, &key.blob());
    put_string(&mut blob, namespace.as_str().as_bytes());
    put_string(&mut blob, b"");
    put_string(&mut blob, hash.name().as_bytes());
    put_string(&mut blob, &inner);

    let encoded = BASE64.encode(&blob);
    let mut out = String::with_capacity(encoded.len() + encoded.len() / ARMOR_COLUMNS + 80);
    out.push_str(ARMOR_BEGIN);
    out.push('\n');
    for line in encoded.as_bytes().chunks(ARMOR_COLUMNS) {
        out.push_str(std::str::from_utf8(line).expect("base64 is ASCII"));
        out.push('\n');
    }
    out.push_str(ARMOR_END);
    out.push('\n');
    out
}
