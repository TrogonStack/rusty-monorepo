//! AWS Secrets Manager text values in existing, fully addressed containers.

mod address;
mod constants;
mod sdk;
#[cfg(test)]
#[path = "aws_tests.rs"]
mod tests;

use super::SecretsError;
pub use address::{
    AwsProfile, AwsProfileError, AwsReference, AwsRegion, AwsRegionError, AwsSecretArn, AwsSecretArnError,
};
use aws_config::profile::ProfileFileCredentialsProvider;
use aws_config::provider_config::ProviderConfig;
use aws_sdk_secretsmanager::config::timeout::TimeoutConfig;
use aws_sdk_secretsmanager::config::{Region, SharedCredentialsProvider};
use aws_sdk_secretsmanager::error::{ProvideErrorMetadata, SdkError};
use aws_sdk_secretsmanager::operation::describe_secret::DescribeSecretOutput;
use aws_sdk_secretsmanager::{Client, Config};
use secrecy::{ExposeSecret, SecretString};
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AwsVersion(String);

impl AwsVersion {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Debug)]
pub struct AwsBackend {
    client: Client,
    identity: aws_sdk_sts::Client,
    profile: AwsProfile,
    region: AwsRegion,
}

// SDK messages and response bodies can contain secrets. Only inspect typed codes.
fn failure<E: ProvideErrorMetadata>(operation: &'static str, error: SdkError<E>) -> SecretsError {
    if matches!(error, SdkError::ResponseError(_)) {
        return SecretsError::InvalidAwsResponse;
    }
    match error.as_service_error().and_then(ProvideErrorMetadata::code) {
        Some("AccessDeniedException" | "AccessDenied") => {
            SecretsError::PermissionDenied(format!("AWS denied {operation}"))
        }
        Some(
            "ResourceNotFoundException" | "InvalidRequestException" | "InvalidParameterException" | "DecryptionFailure",
        ) if operation == "GetSecretValue" => SecretsError::InvalidAwsResponse,
        Some("ResourceNotFoundException") => SecretsError::Unavailable(format!(
            "AWS {operation}: secret or version not found, provision the container first"
        )),
        _ => SecretsError::Unavailable(format!("AWS {operation} failed, check profile and permissions")),
    }
}

impl AwsBackend {
    pub fn new(profile: AwsProfile, region: AwsRegion) -> Self {
        let target = Region::new(region.as_str().to_owned());
        let timeout = TimeoutConfig::builder()
            .operation_timeout(Duration::from_secs(60))
            .build();
        let provider_config = ProviderConfig::default()
            .with_region(Some(target.clone()))
            .with_timeout_config(timeout.clone())
            .with_http_client(sdk::credential_client());
        // The default credential chain can silently choose environment credentials over this profile.
        let credentials = SharedCredentialsProvider::new(
            ProfileFileCredentialsProvider::builder()
                .configure(&provider_config)
                .profile_name(profile.as_str())
                .build(),
        );
        let client = Client::from_conf(
            Config::builder()
                .behavior_version_latest()
                .region(target.clone())
                .endpoint_url(format!("https://secretsmanager.{region}.amazonaws.com"))
                .credentials_provider(credentials.clone())
                .timeout_config(timeout.clone())
                .build(),
        );
        let identity = aws_sdk_sts::Client::from_conf(
            aws_sdk_sts::Config::builder()
                .behavior_version_latest()
                .region(target)
                .endpoint_url(format!("https://sts.{region}.amazonaws.com"))
                .credentials_provider(credentials)
                .timeout_config(timeout)
                .build(),
        );
        Self {
            client,
            identity,
            profile,
            region,
        }
    }

    #[cfg(test)]
    fn with_client(mut self, client: Client) -> Self {
        self.client = client;
        self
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
        let caller = self
            .identity
            .get_caller_identity()
            .send()
            .await
            .map_err(|err| failure("GetCallerIdentity", err))?;
        let account = caller.account().ok_or(SecretsError::InvalidAwsResponse)?;
        if account.len() != 12 || !account.bytes().all(|b| b.is_ascii_digit()) {
            return Err(SecretsError::InvalidAwsResponse);
        }
        Ok(())
    }

    async fn describe_secret(&self, secret: &AwsSecretArn) -> Result<DescribeSecretOutput, SecretsError> {
        if secret.region() != self.region() {
            return Err(SecretsError::InvalidAwsResponse);
        }
        let description = self
            .client
            .describe_secret()
            .secret_id(secret.as_str())
            .send()
            .await
            .map_err(|err| failure("DescribeSecret", err))?;
        if description.arn() != Some(secret.as_str())
            || description.deleted_date().is_some()
            || description.last_changed_date().is_none()
        {
            return Err(SecretsError::InvalidAwsResponse);
        }
        Ok(description)
    }

    pub async fn get_latest(&self, secret: &AwsSecretArn) -> Result<Option<SecretString>, SecretsError> {
        let description = self.describe_secret(secret).await?;
        let Some(versions) = description.version_ids_to_stages().filter(|map| !map.is_empty()) else {
            return Ok(None);
        };
        let mut current = versions
            .iter()
            .filter(|(_, stages)| stages.iter().any(|s| s == constants::CURRENT));
        let Some((id, _)) = current.next() else {
            return Err(SecretsError::InvalidAwsResponse);
        };
        if current.next().is_some() {
            return Err(SecretsError::InvalidAwsResponse);
        }
        self.get_version(secret, &AwsVersion(id.clone())).await
    }

    pub async fn get_version(
        &self,
        secret: &AwsSecretArn,
        version: &AwsVersion,
    ) -> Result<Option<SecretString>, SecretsError> {
        if secret.region() != self.region() || !valid_version(version.as_str()) {
            return Err(SecretsError::InvalidAwsResponse);
        }
        // Specifying both forces Secrets Manager to reject a concurrently superseded write.
        let response = self
            .client
            .get_secret_value()
            .secret_id(secret.as_str())
            .version_id(version.as_str())
            .version_stage(constants::CURRENT)
            .send()
            .await
            .map_err(|err| failure("GetSecretValue", err))?;
        if response.arn() != Some(secret.as_str())
            || response.version_id() != Some(version.as_str())
            || !response
                .version_stages()
                .iter()
                .any(|stage| stage == constants::CURRENT)
            || response.secret_binary().is_some()
        {
            return Err(SecretsError::InvalidAwsResponse);
        }
        let value = response
            .secret_string
            .filter(|text| (1..=65536).contains(&text.len()))
            .ok_or(SecretsError::InvalidAwsResponse)?;
        Ok(Some(SecretString::from(value)))
    }

    pub(crate) fn validate_value(value: &SecretString) -> Result<(), SecretsError> {
        if !(1..=65536).contains(&value.expose_secret().len()) {
            return Err(SecretsError::Unavailable("AWS secret must be 1 to 65536 bytes".into()));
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
        let response = self
            .client
            .put_secret_value()
            .secret_id(secret.as_str())
            .secret_string(value.expose_secret())
            .send()
            .await
            .map_err(|err| failure("PutSecretValue", err))?;
        if response.arn() != Some(secret.as_str())
            || !response
                .version_stages()
                .iter()
                .any(|stage| stage == constants::CURRENT)
        {
            return Err(SecretsError::InvalidAwsResponse);
        }
        let id = response
            .version_id
            .filter(|id| valid_version(id))
            .ok_or(SecretsError::InvalidAwsResponse)?;
        Ok(Some(AwsVersion(id)))
    }
}

fn valid_version(id: &str) -> bool {
    (32..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}
