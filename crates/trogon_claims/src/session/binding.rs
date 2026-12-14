use std::collections::BTreeSet;

use serde::{de, ser, Deserialize, Serialize};

use crate::binding::Binding;
use crate::claim_property_key::ClaimPropertyKey;
use crate::claim_text::ClaimText;
use crate::confirmation::Confirmation;
use crate::constants::{
    JWK_PRIVATE_MEMBERS, KTY_OCT, MEMBER_ALG, MEMBER_CRV, MEMBER_JKT, MEMBER_JKU, MEMBER_JWE, MEMBER_JWK, MEMBER_KID,
    MEMBER_KTY, MEMBER_USE, MEMBER_X5T_S256,
};
use crate::jwk::Jwk;
use crate::verified_binding::BindingMethod;

#[derive(Serialize, Deserialize)]
pub(super) enum Constraint {
    Bearer,
    Asserted(Box<Assertion>),
}

#[derive(Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub(super) struct Assertion {
    jwk: Option<PublicKey>,
    jku: Option<String>,
    kid: Option<String>,
    x5t_s256: Option<String>,
    jkt: Option<String>,
    other: Vec<(ClaimPropertyKey, String)>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PublicKey {
    kty: String,
    kid: Option<String>,
    alg: Option<String>,
    key_use: Option<String>,
    crv: Option<String>,
    members: Vec<(ClaimPropertyKey, String)>,
}

fn fields(values: &[(ClaimPropertyKey, ClaimText)]) -> Vec<(ClaimPropertyKey, String)> {
    values.iter().map(|(k, v)| (k.clone(), v.as_str().to_owned())).collect()
}

fn restore_fields<E: de::Error>(
    entries: Vec<(ClaimPropertyKey, String)>,
    reserved: &[&str],
) -> Result<Vec<(ClaimPropertyKey, ClaimText)>, E> {
    let mut seen = BTreeSet::new();
    for (key, _) in &entries {
        if reserved.contains(&key.as_str()) || !seen.insert(key) {
            return Err(E::custom("invalid extension name"));
        }
    }
    Ok(entries.into_iter().map(|(k, v)| (k, ClaimText::from(v))).collect())
}

impl From<&Jwk> for PublicKey {
    fn from(jwk: &Jwk) -> Self {
        Self {
            kty: jwk.kty().as_str().to_owned(),
            kid: jwk.kid().map(ToString::to_string),
            alg: jwk.alg().map(ToString::to_string),
            key_use: jwk.key_use().map(ToString::to_string),
            crv: jwk.crv().map(ToString::to_string),
            members: fields(jwk.members()),
        }
    }
}

impl PublicKey {
    fn restore<E: de::Error>(self) -> Result<Jwk, E> {
        if self.kty == KTY_OCT
            || self
                .members
                .iter()
                .any(|(k, _)| JWK_PRIVATE_MEMBERS.contains(&k.as_str()))
        {
            return Err(E::custom("expected a public key"));
        }
        Ok(Jwk {
            kty: ClaimText::from(self.kty),
            kid: self.kid.map(ClaimText::from),
            alg: self.alg.map(ClaimText::from),
            key_use: self.key_use.map(ClaimText::from),
            crv: self.crv.map(ClaimText::from),
            members: restore_fields(
                self.members,
                &[MEMBER_KTY, MEMBER_KID, MEMBER_ALG, MEMBER_USE, MEMBER_CRV],
            )?,
        })
    }
}

impl Constraint {
    pub(super) fn capture<E: ser::Error>(binding: &Binding) -> Result<Self, E> {
        let assertion = match binding {
            Binding::Bearer => return Ok(Self::Bearer),
            Binding::Asserted(cnf) => {
                if cnf.has_jwe() {
                    return Err(E::custom("encrypted confirmation keys cannot be persisted"));
                }
                Assertion {
                    jwk: cnf.jwk().map(PublicKey::from),
                    jku: cnf.jku().map(ToString::to_string),
                    kid: cnf.kid().map(ToString::to_string),
                    x5t_s256: cnf.x5t_s256().map(ToString::to_string),
                    jkt: cnf.jkt().map(ToString::to_string),
                    other: fields(cnf.other_members()),
                }
            }
            Binding::Verified(proof) => {
                let text = Some(proof.thumbprint().to_owned());
                match proof.method() {
                    BindingMethod::Dpop => Assertion {
                        jkt: text,
                        ..Assertion::default()
                    },
                    BindingMethod::MutualTls => Assertion {
                        x5t_s256: text,
                        ..Assertion::default()
                    },
                }
            }
        };
        Ok(Self::Asserted(Box::new(assertion)))
    }

    pub(super) fn restore<E: de::Error>(self) -> Result<Binding, E> {
        let Self::Asserted(cnf) = self else {
            return Ok(Binding::Bearer);
        };
        if cnf.jwk.is_some() && cnf.jku.is_some() {
            return Err(E::custom("ambiguous confirmation key"));
        }
        if cnf.jwk.is_none()
            && cnf.jku.is_none()
            && cnf.kid.is_none()
            && cnf.jkt.is_none()
            && cnf.x5t_s256.is_none()
            && cnf.other.is_empty()
        {
            return Err(E::custom("empty confirmation"));
        }
        Ok(Binding::Asserted(Box::new(Confirmation {
            jwk: cnf.jwk.map(PublicKey::restore).transpose()?,
            jwe: None,
            jku: cnf.jku.map(ClaimText::from),
            kid: cnf.kid.map(ClaimText::from),
            x5t_s256: cnf.x5t_s256.map(ClaimText::from),
            jkt: cnf.jkt.map(ClaimText::from),
            other: restore_fields(
                cnf.other,
                &[
                    MEMBER_JWK,
                    MEMBER_JWE,
                    MEMBER_JKU,
                    MEMBER_KID,
                    MEMBER_X5T_S256,
                    MEMBER_JKT,
                ],
            )?,
        })))
    }
}
