use std::collections::BTreeMap;
use std::net::IpAddr;
use std::time::Duration;

use serde::{de, Deserialize, Deserializer, Serialize, Serializer};

use crate::authentication_type::AuthenticationType;
use crate::claim::Claim;
use crate::claim_property_key::ClaimPropertyKey;
use crate::claim_text::ClaimText;
use crate::claim_type::ClaimType;
use crate::claim_value::ClaimValue;
use crate::client_id::ClientId;
use crate::constants::NANOS_PER_SECOND;
use crate::issuer::Issuer;
use crate::subject_id::SubjectId;
use crate::timestamp::Timestamp;
use crate::unsigned63::Unsigned63;
use crate::utc_offset::UtcOffset;

macro_rules! validated_text {
    ($($name:ident),+) => {$(
        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_str(self.as_str())
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                Self::try_new(String::deserialize(deserializer)?).map_err(de::Error::custom)
            }
        }
    )+};
}

validated_text!(
    AuthenticationType,
    ClaimPropertyKey,
    ClaimType,
    ClientId,
    Issuer,
    SubjectId
);

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ClaimRecord {
    claim_type: ClaimType,
    value: Value,
    issuer: Issuer,
    original_issuer: Option<Issuer>,
    properties: Vec<(ClaimPropertyKey, String)>,
}

impl Serialize for Claim {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        ClaimRecord {
            claim_type: self.claim_type().clone(),
            value: Value::from(self.value()),
            issuer: self.issuer().clone(),
            original_issuer: self.explicit_original_issuer().cloned(),
            properties: self
                .properties()
                .iter()
                .map(|(key, value)| (key.clone(), value.as_str().to_owned()))
                .collect(),
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Claim {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let record = ClaimRecord::deserialize(deserializer)?;
        let mut builder = Claim::builder(record.claim_type, record.value.restore::<D::Error>()?).issuer(record.issuer);
        if let Some(issuer) = record.original_issuer {
            builder = builder.original_issuer(issuer);
        }
        for (key, value) in unique(record.properties).map_err(de::Error::custom)? {
            builder = builder.property(key, ClaimText::from(value));
        }
        Ok(builder.build())
    }
}

fn unique<T>(entries: Vec<(ClaimPropertyKey, T)>) -> Result<BTreeMap<ClaimPropertyKey, T>, &'static str> {
    let mut map = BTreeMap::new();
    for (key, value) in entries {
        if map.insert(key, value).is_some() {
            return Err("duplicate session property");
        }
    }
    Ok(map)
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
enum Value {
    Text(String),
    Integer(i64),
    Unsigned(u64),
    DoubleBits(u64),
    Boolean(bool),
    Timestamp(i64, u32, i32),
    Duration(u64, u32),
    Bytes(Vec<u8>),
    IpAddr(IpAddr),
    List(Vec<Value>),
    Map(Vec<(ClaimPropertyKey, Value)>),
}

impl From<&ClaimValue> for Value {
    fn from(value: &ClaimValue) -> Self {
        match value {
            ClaimValue::Text(text) => Self::Text(text.as_str().to_owned()),
            ClaimValue::Integer(n) => Self::Integer(*n),
            ClaimValue::Unsigned(n) => Self::Unsigned(n.get()),
            ClaimValue::Double(n) => Self::DoubleBits(n.to_bits()),
            ClaimValue::Boolean(b) => Self::Boolean(*b),
            ClaimValue::Timestamp(t) => Self::Timestamp(t.secs(), t.nanos(), t.offset().minutes()),
            ClaimValue::Duration(d) => Self::Duration(d.as_secs(), d.subsec_nanos()),
            ClaimValue::Bytes(bytes) => Self::Bytes(bytes.clone()),
            ClaimValue::IpAddr(ip) => Self::IpAddr(*ip),
            ClaimValue::List(items) => Self::List(items.iter().map(Self::from).collect()),
            ClaimValue::Map(entries) => Self::Map(entries.iter().map(|(k, v)| (k.clone(), Self::from(v))).collect()),
        }
    }
}

impl Value {
    fn restore<E: de::Error>(self) -> Result<ClaimValue, E> {
        Ok(match self {
            Self::Text(text) => ClaimValue::Text(ClaimText::from(text)),
            Self::Integer(n) => ClaimValue::Integer(n),
            Self::Unsigned(n) => ClaimValue::Unsigned(Unsigned63::try_new(n).map_err(E::custom)?),
            Self::DoubleBits(bits) => ClaimValue::Double(f64::from_bits(bits)),
            Self::Boolean(b) => ClaimValue::Boolean(b),
            Self::Timestamp(secs, nanos, minutes) => {
                let offset = UtcOffset::try_from_minutes(minutes).map_err(E::custom)?;
                ClaimValue::Timestamp(Timestamp::try_new(secs, nanos, offset).map_err(E::custom)?)
            }
            Self::Duration(_, nanos) if nanos >= NANOS_PER_SECOND => return Err(E::custom("invalid duration")),
            Self::Duration(secs, nanos) => ClaimValue::Duration(Duration::new(secs, nanos)),
            Self::Bytes(bytes) => ClaimValue::Bytes(bytes),
            Self::IpAddr(ip) => ClaimValue::IpAddr(ip),
            Self::List(items) => ClaimValue::List(items.into_iter().map(Self::restore).collect::<Result<_, E>>()?),
            Self::Map(entries) => ClaimValue::Map(
                unique(entries)
                    .map_err(E::custom)?
                    .into_iter()
                    .map(|(k, v)| Ok((k, v.restore::<E>()?)))
                    .collect::<Result<_, E>>()?,
            ),
        })
    }
}
