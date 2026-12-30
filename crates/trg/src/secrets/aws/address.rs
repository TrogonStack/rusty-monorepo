use crate::secrets::SecretPath;
use serde::Deserialize;
use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("AWS profile must be a nonempty profile name")]
pub struct AwsProfileError;

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Deserialize)]
#[serde(try_from = "String")]
pub struct AwsProfile(String);

impl AwsProfile {
    pub fn parse(raw: &str) -> Result<Self, AwsProfileError> {
        if raw.is_empty()
            || raw.starts_with('-')
            || !raw.bytes().all(|b| b.is_ascii_alphanumeric() || b"_-.@+=".contains(&b))
        {
            return Err(AwsProfileError);
        }
        Ok(Self(raw.into()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for AwsProfile {
    type Error = AwsProfileError;
    fn try_from(raw: String) -> Result<Self, Self::Error> {
        Self::parse(&raw)
    }
}

impl fmt::Display for AwsProfile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("expected a commercial AWS region such as us-west-2")]
pub struct AwsRegionError;

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Deserialize)]
#[serde(try_from = "String")]
pub struct AwsRegion(String);

impl AwsRegion {
    pub fn parse(raw: &str) -> Result<Self, AwsRegionError> {
        let mut parts = raw.split('-');
        let (Some(area), Some(location), Some(number), None) = (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Err(AwsRegionError);
        };
        if !matches!(area, "us" | "ca" | "mx" | "sa" | "eu" | "il" | "af" | "me" | "ap")
            || location.is_empty()
            || location.len() > 32
            || !location.bytes().all(|b| b.is_ascii_lowercase())
            || !(1..=2).contains(&number.len())
            || number.starts_with('0')
            || !number.bytes().all(|b| b.is_ascii_digit())
        {
            return Err(AwsRegionError);
        }
        Ok(Self(raw.into()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for AwsRegion {
    type Error = AwsRegionError;
    fn try_from(raw: String) -> Result<Self, Self::Error> {
        Self::parse(&raw)
    }
}

impl fmt::Display for AwsRegion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("expected a full AWS Secrets Manager ARN including the six-character suffix")]
pub struct AwsSecretArnError;

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AwsSecretArn {
    path: SecretPath,
    region: AwsRegion,
}

impl AwsSecretArn {
    #[cfg_attr(
        dylint_lib = "trogon_dylint_lints",
        expect(
            discarded_error_source,
            reason = "A malformed ARN may contain a pasted secret. Keep all untrusted address fragments out of errors."
        )
    )]
    pub fn parse(raw: &str) -> Result<Self, AwsSecretArnError> {
        let mut fields = raw
            .strip_prefix("arn:aws:secretsmanager:")
            .ok_or(AwsSecretArnError)?
            .split(':');
        let (Some(region), Some(account), Some("secret"), Some(resource), None) = (
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
        ) else {
            return Err(AwsSecretArnError);
        };
        let (name, suffix) = resource.rsplit_once('-').ok_or(AwsSecretArnError)?;
        if account.len() != 12
            || !account.bytes().all(|b| b.is_ascii_digit())
            || suffix.len() != 6
            || !suffix.bytes().all(|b| b.is_ascii_alphanumeric())
            || !(1..=512).contains(&name.len())
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"/_+=.@-".contains(&b))
        {
            return Err(AwsSecretArnError);
        }
        Ok(Self {
            path: SecretPath::parse(raw).map_err(|_| AwsSecretArnError)?,
            region: AwsRegion::parse(region).map_err(|_| AwsSecretArnError)?,
        })
    }

    pub fn as_str(&self) -> &str {
        self.path.as_str()
    }
    pub fn region(&self) -> &AwsRegion {
        &self.region
    }
    pub fn as_path(&self) -> SecretPath {
        self.path.clone()
    }
}

impl fmt::Display for AwsSecretArn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct AwsReference(AwsSecretArn);

impl AwsReference {
    pub fn new(secret: AwsSecretArn) -> Self {
        Self(secret)
    }
    pub fn secret(&self) -> &AwsSecretArn {
        &self.0
    }
}
