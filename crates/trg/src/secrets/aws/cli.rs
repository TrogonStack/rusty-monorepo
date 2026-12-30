use super::{invalid_response, AwsBackend};
use crate::secrets::telemetry::CliSpan;
use crate::secrets::{BackendKind, SecretsError};
use secrecy::{ExposeSecret, SecretString};
use serde::de::DeserializeOwned;
use std::process::{Output, Stdio};
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;
use tracing::Instrument;

impl AwsBackend {
    fn command(&self) -> Command {
        let mut command = Command::new(&self.bin);
        command
            .args([
                "--profile",
                self.profile().as_str(),
                "--region",
                self.region().as_str(),
                "--no-cli-pager",
                "--no-cli-auto-prompt",
                "--output",
                "json",
            ])
            .env("AWS_IGNORE_CONFIGURED_ENDPOINT_URLS", "true")
            .env("AWS_CLI_FILE_ENCODING", "UTF-8")
            .env("AWS_CLI_HISTORY_FILE", "/dev/null")
            .env_remove("AWS_DATA_PATH")
            .env_remove("AWS_ENDPOINT_URL")
            .env_remove("AWS_ENDPOINT_URL_SECRETS_MANAGER")
            .env_remove("AWS_ENDPOINT_URL_STS")
            .env_remove("AWS_CA_BUNDLE")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        command
    }

    async fn history_disabled(&self) -> Result<(), SecretsError> {
        // AWS CLI history can persist both request and response payloads.
        let mut command = self.command();
        command.args(["configure", "get", "cli_history"]);
        let output = invoke(command, "configure get cli_history", None).await?;
        let absent = output.status.code() == Some(1) && output.stdout.is_empty() && output.stderr.is_empty();
        if absent || (output.status.success() && output.stdout.trim_ascii() == b"disabled") {
            return Ok(());
        }
        Err(SecretsError::Unavailable(
            "cannot confirm AWS CLI history is disabled for this profile".into(),
        ))
    }

    #[cfg_attr(
        dylint_lib = "trogon_dylint_lints",
        expect(
            discarded_error_source,
            reason = "Decoder diagnostics may contain the secret payload, so report a fixed message only."
        )
    )]
    pub(super) async fn request<T: DeserializeOwned>(
        &self,
        service: &'static str,
        operation: &'static str,
        args: &[&str],
        value: Option<&SecretString>,
    ) -> Result<T, SecretsError> {
        self.history_disabled().await?;
        let endpoint = format!("https://{service}.{}.amazonaws.com", self.region());
        let mut command = self.command();
        command
            .args(["--endpoint-url", &endpoint, service, operation])
            .args(args);
        let output = invoke(command, operation, value).await?;
        // Neither the CLI's diagnostics nor JSON decoder errors are safe to render.
        if !output.status.success() {
            let diagnostic = String::from_utf8_lossy(&output.stderr);
            if diagnostic.contains("(AccessDeniedException)") || diagnostic.contains("(AccessDenied)") {
                return Err(SecretsError::PermissionDenied(format!("AWS denied {operation}")));
            }
            // Describe already selected a current version. A rejected version/stage
            // pair must stop the read even when the caller supplied a fallback.
            if operation == "get-secret-value"
                && [
                    "(ResourceNotFoundException)",
                    "(InvalidRequestException)",
                    "(InvalidParameterException)",
                    "(DecryptionFailure)",
                ]
                .iter()
                .any(|code| diagnostic.contains(code))
            {
                return Err(invalid_response());
            }
            if diagnostic.contains("(ResourceNotFoundException)") {
                return Err(SecretsError::Unavailable(format!(
                    "AWS {operation}: secret or version not found, provision the container first"
                )));
            }
            return Err(SecretsError::Unavailable(format!(
                "AWS {operation} failed, check profile and permissions"
            )));
        }
        serde_json::from_slice(&output.stdout).map_err(|_| invalid_response())
    }
}

#[cfg_attr(
    dylint_lib = "trogon_dylint_lints",
    expect(
        discarded_error_source,
        reason = "Transport diagnostics must not disclose the CLI environment, stdin or program path."
    )
)]
async fn invoke(
    mut command: Command,
    operation: &'static str,
    value: Option<&SecretString>,
) -> Result<Output, SecretsError> {
    let span = CliSpan::start(BackendKind::AwsSecretsManager, "aws", operation);
    if value.is_some() {
        command.stdin(Stdio::piped());
    }
    let exchange = async {
        let mut child = command.spawn()?;
        span.spawned(child.id());
        if let Some(secret) = value {
            let mut pipe = child
                .stdin
                .take()
                .ok_or_else(|| std::io::Error::other("missing stdin"))?;
            pipe.write_all(secret.expose_secret().as_bytes()).await?;
            pipe.shutdown().await?;
        }
        child.wait_with_output().await
    };
    let output = tokio::time::timeout(Duration::from_secs(60), exchange)
        .instrument(span.span().clone())
        .await
        .map_err(|_| SecretsError::Transport(format!("AWS {operation} timed out")))?
        .map_err(|_| SecretsError::Transport(format!("could not run aws {operation}")))?;
    span.exited(&output.status);
    Ok(output)
}
