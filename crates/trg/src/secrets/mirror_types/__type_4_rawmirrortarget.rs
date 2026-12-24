#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// One entry of `targets` as the file spelled it: either a var (`backend`
/// with `path` and `key`, `ref`, or `secret`), or `backend` with `transit_key`
/// and optionally `transit_mount`.
///
/// Both spellings share one table because the fields present tell which one
/// applies, the way they do for a signer address. The choice is made while
/// parsing, so a Transit target that also carries an address, or a mount with
/// no key, cannot be built.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(try_from = "RawMirrorTargetFields")]
pub enum RawMirrorTarget {
    Var(RawSecretVar),
    Transit(RawTransitTarget),
}

impl TryFrom<RawMirrorTargetFields> for RawMirrorTarget {
    type Error = RawMirrorTargetError;

    fn try_from(fields: RawMirrorTargetFields) -> Result<Self, Self::Error> {
        let has_address =
            fields.path.is_some() || fields.key.is_some() || fields.reference.is_some() || fields.secret.is_some();
        match (fields.transit_key, fields.transit_mount) {
            (None, None) => {
                let address = RawAddress::from_parts(
                    &fields.backend,
                    fields.path,
                    fields.key,
                    fields.reference,
                    fields.secret,
                )?;
                Ok(Self::Var(RawSecretVar::new(fields.backend, address)))
            }
            _ if has_address => Err(RawMirrorTargetError::MixedTarget),
            (None, Some(_)) => Err(RawMirrorTargetError::MissingTransitKey),
            (Some(transit_key), transit_mount) => Ok(Self::Transit(RawTransitTarget {
                backend: fields.backend,
                transit_key,
                transit_mount,
            })),
        }
    }
}
