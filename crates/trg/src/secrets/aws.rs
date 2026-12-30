//! AWS Secrets Manager text values in existing, fully addressed containers.
//! The AWS CLI owns credential resolution, including SSO session refresh.

mod address;
mod cli;
#[cfg(test)]
#[path = "aws_tests.rs"]
mod tests;

use super::SecretsError;
pub use address::{
    AwsProfile, AwsProfileError, AwsReference, AwsRegion, AwsRegionError, AwsSecretArn, AwsSecretArnError,
};
use secrecy::{ExposeSecret, SecretString};
use serde::Deserialize;
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AwsVersion(String);

impl AwsVersion {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Debug)]
pub struct AwsBackend {
    bin: PathBuf,
    profile: AwsProfile,
    region: AwsRegion,
}

#[derive(Deserialize)]
struct Description {
    #[serde(rename = "ARN")]
    arn: String,
    #[serde(rename = "VersionIdsToStages", default)]
    versions: HashMap<String, Vec<String>>,
    #[serde(rename = "DeletedDate")]
    deleted: Option<serde_json::Value>,
    #[serde(rename = "LastChangedDate")]
    last_changed: Option<serde_json::Value>,
}

#[derive(Deserialize)]
struct VersionResponse {
    #[serde(rename = "ARN")]
    arn: String,
    #[serde(rename = "VersionId")]
    id: String,
    #[serde(rename = "VersionStages")]
    stages: Vec<String>,
    #[serde(rename = "SecretString")]
    value: Option<SecretString>,
}

impl VersionResponse {
    fn current(&self, secret: &AwsSecretArn) -> bool {
        self.arn == secret.as_str() && self.stages.iter().any(|s| s == "AWSCURRENT") && valid_version(&self.id)
    }
}

fn invalid_response() -> SecretsError {
    SecretsError::Unavailable("AWS returned an unexpected secret, version, or payload".into())
}

impl AwsBackend {
    pub fn new(profile: AwsProfile, region: AwsRegion) -> Self {
        Self {
            bin: "aws".into(),
            profile,
            region,
        }
    }

    pub fn profile(&self) -> &AwsProfile {
        &self.profile
    }

    pub fn region(&self) -> &AwsRegion {
        &self.region
    }

    pub fn describe(&self) -> String {
        format!("AWS Secrets Manager (profile {}, region {})", self.profile, self.region)
    }

    pub async fn probe(&self) -> Result<(), SecretsError> {
        #[derive(Deserialize)]
        struct Caller {
            #[serde(rename = "Account")]
            account: String,
        }
        let caller: Caller = self.request("sts", "get-caller-identity", &[], None).await?;
        if caller.account.len() != 12 || !caller.account.bytes().all(|b| b.is_ascii_digit()) {
            return Err(invalid_response());
        }
        Ok(())
    }

    async fn describe_secret(&self, secret: &AwsSecretArn) -> Result<Description, SecretsError> {
        if secret.region() != self.region() {
            return Err(SecretsError::Unavailable(
                "AWS secret ARN region does not match the backend".into(),
            ));
        }
        let description: Description = self
            .request(
                "secretsmanager",
                "describe-secret",
                &["--secret-id", secret.as_str()],
                None,
            )
            .await?;
        if description.arn != secret.as_str() || description.deleted.is_some() || description.last_changed.is_none() {
            return Err(invalid_response());
        }
        Ok(description)
    }

    pub async fn get_latest(&self, secret: &AwsSecretArn) -> Result<Option<SecretString>, SecretsError> {
        let description = self.describe_secret(secret).await?;
        if description.versions.is_empty() {
            return Ok(None);
        }
        let mut current = description
            .versions
            .iter()
            .filter(|(_, stages)| stages.iter().any(|s| s == "AWSCURRENT"));
        let Some((id, _)) = current.next() else {
            return Err(invalid_response());
        };
        if current.next().is_some() {
            return Err(invalid_response());
        }
        self.get_version(secret, &AwsVersion(id.clone())).await
    }

    pub async fn get_version(
        &self,
        secret: &AwsSecretArn,
        version: &AwsVersion,
    ) -> Result<Option<SecretString>, SecretsError> {
        if secret.region() != self.region() || !valid_version(version.as_str()) {
            return Err(invalid_response());
        }
        // Specifying both forces Secrets Manager to reject a concurrently superseded write.
        let response: VersionResponse = self
            .request(
                "secretsmanager",
                "get-secret-value",
                &[
                    "--secret-id",
                    secret.as_str(),
                    "--version-id",
                    version.as_str(),
                    "--version-stage",
                    "AWSCURRENT",
                ],
                None,
            )
            .await?;
        if !response.current(secret) || response.id != version.0 || response.value.is_none() {
            return Err(invalid_response());
        }
        Ok(response.value)
    }

    pub(crate) fn validate_value(value: &SecretString) -> Result<(), SecretsError> {
        if !(1..=65536).contains(&value.expose_secret().len()) {
            return Err(SecretsError::Unavailable("AWS secret must be 1 to 65536 bytes".into()));
        }
        // The AWS CLI's text reader translates CR and CRLF to LF before transmission.
        if value.expose_secret().contains('\r') {
            return Err(SecretsError::Unavailable(
                "AWS CLI secret strings cannot preserve carriage returns".into(),
            ));
        }
        Ok(())
    }

    pub async fn add_version(
        &self,
        secret: &AwsSecretArn,
        value: &SecretString,
    ) -> Result<Option<AwsVersion>, SecretsError> {
        Self::validate_value(value)?;
        // AWS also accepts partial ARNs. Resolve the exact resource before sending a value.
        self.describe_secret(secret).await?;
        let response: VersionResponse = self
            .request(
                "secretsmanager",
                "put-secret-value",
                &["--secret-id", secret.as_str(), "--secret-string", "file:///dev/stdin"],
                Some(value),
            )
            .await?;
        if !response.current(secret) {
            return Err(invalid_response());
        }
        Ok(Some(AwsVersion(response.id)))
    }
}

fn valid_version(id: &str) -> bool {
    (32..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}
