//! `[git.ssh.signers.<name>]`: who may sign, and where each signature comes from.
//!
//! A signer is picked by the public key git hands the signing program, so the
//! public key is the identity and the addresses are only where its private half
//! can be reached. Each signer lists one address and, optionally, fallbacks;
//! an address is either an OpenBao Transit key or an SSH agent socket, in
//! whatever order the operator prefers.

mod constants;

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine as _;
use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::secrets::openbao::expand_tilde;
use crate::secrets::{BackendKind, SecretsSection};

use constants::{DEFAULT_TRANSIT_MOUNT, ED25519, ED25519_KEY_LEN, RSA, RSA_MAX_MODULUS_BYTES, RSA_MIN_MODULUS_BYTES};

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PublicKeyError {
    #[error("a public key must read `<type> <base64> [comment]`")]
    Shape,

    #[error("the key blob is not valid base64")]
    Encoding(#[source] base64::DecodeError),

    #[error("the key blob is not valid: {0}")]
    Blob(&'static str),

    #[error("`{0}` keys are not supported: only ssh-ed25519 and ssh-rsa can be signed with here")]
    Unsupported(String),
}

#[path = "signers_types/__type_1_publickey.rs"]
mod __type_1_publickey;
pub use self::__type_1_publickey::PublicKey;

#[path = "signers_types/__type_2_rsapublickey.rs"]
mod __type_2_rsapublickey;
pub use self::__type_2_rsapublickey::RsaPublicKey;

fn strip_leading_zeros(bytes: &[u8]) -> &[u8] {
    let zeros = bytes.iter().take_while(|&&b| b == 0).count();
    &bytes[zeros..]
}

fn put_mpint(out: &mut Vec<u8>, bytes: &[u8]) {
    if bytes.first().is_some_and(|b| b & 0x80 != 0) {
        let mut padded = Vec::with_capacity(bytes.len() + 1);
        padded.push(0);
        padded.extend_from_slice(bytes);
        put_string(out, &padded);
    } else {
        put_string(out, bytes);
    }
}

pub fn put_string(out: &mut Vec<u8>, bytes: &[u8]) {
    let len = u32::try_from(bytes.len()).expect("an SSH string is shorter than 4 GiB");
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(bytes);
}

pub fn read_string<'a>(input: &mut &'a [u8]) -> Option<&'a [u8]> {
    let (len, rest) = input.split_at_checked(4)?;
    let len = u32::from_be_bytes(len.try_into().ok()?) as usize;
    let (string, rest) = rest.split_at_checked(len)?;
    *input = rest;
    Some(string)
}

#[path = "signers_types/__type_3_signernameerror.rs"]
mod __type_3_signernameerror;
pub use self::__type_3_signernameerror::SignerNameError;

#[path = "signers_types/__type_4_signername.rs"]
mod __type_4_signername;
pub use self::__type_4_signername::SignerName;

#[path = "signers_types/__type_5_gitsection.rs"]
mod __type_5_gitsection;
pub use self::__type_5_gitsection::GitSection;

#[path = "signers_types/__type_6_gitsshsection.rs"]
mod __type_6_gitsshsection;
pub use self::__type_6_gitsshsection::GitSshSection;

#[path = "signers_types/__type_7_rawsigner.rs"]
mod __type_7_rawsigner;
pub use self::__type_7_rawsigner::RawSigner;

#[path = "signers_types/__type_8_rawprimaryaddress.rs"]
mod __type_8_rawprimaryaddress;
pub use self::__type_8_rawprimaryaddress::RawPrimaryAddress;

#[path = "signers_types/__type_9_rawaddress.rs"]
mod __type_9_rawaddress;
pub use self::__type_9_rawaddress::RawAddress;

impl From<&RawPrimaryAddress> for RawAddress {
    fn from(primary: &RawPrimaryAddress) -> Self {
        Self {
            backend: primary.backend.clone(),
            transit_key: primary.transit_key.clone(),
            transit_mount: primary.transit_mount.clone(),
            ssh_agent: primary.ssh_agent.clone(),
        }
    }
}

#[path = "signers_types/__type_10_signerconfigerror.rs"]
mod __type_10_signerconfigerror;
pub use self::__type_10_signerconfigerror::SignerConfigError;

#[path = "signers_types/__type_11_transitkeyname.rs"]
mod __type_11_transitkeyname;
pub use self::__type_11_transitkeyname::TransitKeyName;

#[path = "signers_types/__type_12_transitmount.rs"]
mod __type_12_transitmount;
pub use self::__type_12_transitmount::TransitMount;

fn is_segment(text: &str) -> bool {
    !text.is_empty()
        && text != "."
        && text != ".."
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

#[path = "signers_types/__type_13_transitaddress.rs"]
mod __type_13_transitaddress;
pub use self::__type_13_transitaddress::TransitAddress;

#[path = "signers_types/__type_14_agentsocket.rs"]
mod __type_14_agentsocket;
pub use self::__type_14_agentsocket::AgentSocket;

#[path = "signers_types/__type_15_signeraddress.rs"]
mod __type_15_signeraddress;
pub use self::__type_15_signeraddress::SignerAddress;

#[path = "signers_types/__type_16_signer.rs"]
mod __type_16_signer;
pub use self::__type_16_signer::Signer;

#[path = "signers_types/__type_17_nosignerforkeyerror.rs"]
mod __type_17_nosignerforkeyerror;
pub use self::__type_17_nosignerforkeyerror::NoSignerForKeyError;

#[path = "signers_types/__type_18_signers.rs"]
mod __type_18_signers;
pub use self::__type_18_signers::Signers;

fn resolve_address(
    signer: &SignerName,
    secrets: &SecretsSection,
    raw: &RawAddress,
) -> Result<SignerAddress, SignerConfigError> {
    let problem = |problem: &str| SignerConfigError::Address {
        signer: signer.clone(),
        problem: problem.to_string(),
    };
    let transit_fields = [&raw.backend, &raw.transit_key, &raw.transit_mount];
    match (&raw.ssh_agent, transit_fields.iter().any(|f| f.is_some())) {
        (Some(_), true) => Err(problem("`ssh_agent` cannot be combined with Transit fields")),
        (None, false) => Err(problem("neither was given")),
        (Some(socket), false) => {
            if socket.trim().is_empty() {
                return Err(problem("`ssh_agent` is empty"));
            }
            Ok(SignerAddress::SshAgent(AgentSocket(expand_tilde(socket))))
        }
        (None, true) => {
            let backend = raw.backend.clone().ok_or_else(|| problem("`backend` is missing"))?;
            let key = raw
                .transit_key
                .clone()
                .ok_or_else(|| problem("`transit_key` is missing"))?;
            let mount = raw
                .transit_mount
                .clone()
                .unwrap_or_else(|| DEFAULT_TRANSIT_MOUNT.to_string());
            match secrets.kind_of(&backend) {
                None => {
                    return Err(SignerConfigError::UndeclaredBackend {
                        signer: signer.clone(),
                        backend,
                        declared: secrets.declared_names().join(", "),
                    })
                }
                Some(BackendKind::Openbao) => {}
                Some(kind) => {
                    return Err(SignerConfigError::NotOpenbao {
                        signer: signer.clone(),
                        backend,
                        kind,
                    })
                }
            }
            if !is_segment(&key) {
                return Err(SignerConfigError::Segment {
                    signer: signer.clone(),
                    field: "transit_key",
                    value: key,
                });
            }
            if !mount.split('/').all(is_segment) {
                return Err(SignerConfigError::Segment {
                    signer: signer.clone(),
                    field: "transit_mount",
                    value: mount,
                });
            }
            Ok(SignerAddress::Transit(TransitAddress {
                backend,
                key: TransitKeyName(key),
                mount: TransitMount(mount),
            }))
        }
    }
}
