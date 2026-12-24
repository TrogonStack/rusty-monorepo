#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Clone)]
pub struct GcpBackend {
    pub(super) project: GcpProject,
    pub(super) account: GcpAccount,
    /// The `gcloud` executable to drive. Held as data rather than hardcoded at
    /// the call site so tests can drive a scripted one and pin the exact argv.
    pub(super) bin: PathBuf,
    /// How long one `gcloud` invocation gets; overridden in tests so a hung
    /// stub does not cost the suite real wall-clock time.
    pub(super) timeout: Duration,
    /// The credential file the environment names, as it was when the backend
    /// was built. Held as data so tests do not depend on, or write to, the
    /// process environment.
    pub(super) credential_file: Option<PathBuf>,
}

impl GcpBackend {
    pub fn new(project: GcpProject, account: GcpAccount) -> Self {
        Self {
            project,
            account,
            bin: PathBuf::from("gcloud"),
            timeout: GCLOUD_TIMEOUT,
            credential_file: std::env::var_os(CREDENTIAL_FILE_OVERRIDE)
                .filter(|path| !path.is_empty())
                .map(PathBuf::from),
        }
    }

    #[cfg(test)]
    pub(crate) fn with_credential_file(mut self, path: Option<PathBuf>) -> Self {
        self.credential_file = path;
        self
    }

    /// The credential file in effect for this backend, verified to be for the
    /// configured account. `None` when the environment names none, so the
    /// stored credential of the account is what `gcloud` uses. An error when it
    /// names one that cannot be matched, which is refused rather than set aside
    /// in favour of some other identity.
    pub fn credential_file(&self) -> Result<Option<VerifiedCredentialFile>, CredentialFileError> {
        self.credential_file
            .as_deref()
            .map(|path| credential_file::verify(path, &self.account))
            .transpose()
    }

    #[cfg(test)]
    pub(crate) fn with_bin(mut self, bin: impl AsRef<std::path::Path>) -> Self {
        self.bin = bin.as_ref().to_path_buf();
        self
    }

    #[cfg(test)]
    pub(crate) fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    pub fn project(&self) -> &GcpProject {
        &self.project
    }

    pub fn account(&self) -> &GcpAccount {
        &self.account
    }

    /// Where this backend puts things, phrased for a person reading command
    /// output.
    pub fn describe(&self) -> String {
        format!(
            "Google Cloud Secret Manager via `gcloud` (project `{}`, account `{}`)",
            self.project, self.account
        )
    }

    /// The bytes of the `latest` version of a secret, or `None` when there is
    /// nothing to read: the secret does not exist, or its newest version is
    /// not one that can be read. `latest` is the newest version in any state, so
    /// a disabled or destroyed one answers `FAILED_PRECONDITION` rather than
    /// falling back to an older one. Neither is a reason to fail: a new version
    /// is the way out of both.
    pub async fn get_latest(&self, secret: &GcpSecretId) -> Result<Option<SecretString>, SecretsError> {
        self.access(secret, LATEST).await
    }

    /// The bytes of one specific version, which unlike `latest` is strongly
    /// consistent right after the version was added. `None` as for
    /// [`Self::get_latest`].
    pub async fn get_version(
        &self,
        secret: &GcpSecretId,
        version: &GcpVersion,
    ) -> Result<Option<SecretString>, SecretsError> {
        self.access(secret, version.as_str()).await
    }

    #[cfg_attr(
        dylint_lib = "trogon_dylint_lints",
        expect(
            discarded_error_source,
            reason = "The payload is a secret and a UTF-8 error carries the bytes it rejected, so neither decode error may travel into a message"
        )
    )]
    pub(super) async fn access(
        &self,
        secret: &GcpSecretId,
        version: &str,
    ) -> Result<Option<SecretString>, SecretsError> {
        let out = self
            .run(
                GcloudCommand::VersionsAccess,
                &[version, &format!("--secret={secret}"), "--format=get(payload.data)"],
                None,
            )
            .await?;

        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr);
            let stderr = stderr.trim();
            if is_unreadable_state(stderr) {
                return Ok(None);
            }
            return match classify(stderr) {
                Failure::NotFound => Ok(None),
                Failure::Denied => Err(self.denied(GcloudCommand::VersionsAccess, stderr)),
                Failure::Other => Err(self.failed(GcloudCommand::VersionsAccess, stderr)),
            };
        }

        let stdout = String::from_utf8_lossy(&out.stdout);
        let bytes = payload_engine()
            .decode(stdout.trim())
            .map_err(|_| self.malformed(secret, "the payload was not the base64 `gcloud` was asked for"))?;
        let text = String::from_utf8(bytes)
            .map_err(|_| self.malformed(secret, "the stored value is not valid UTF-8, which `trg` cannot carry"))?;
        Ok(Some(SecretString::from(text)))
    }

    /// Add `value` as a new version of a secret that already exists.
    ///
    /// The value goes to `gcloud` on stdin and is written exactly as given.
    /// A secret that is not there is [`SecretsError::MissingContainer`],
    /// never a reason to create one.
    ///
    /// Answers with the version that was created, so a readback can name it
    /// rather than ask `latest`, an alias that may lag behind the write. `None`
    /// when `gcloud` succeeded without saying which: the write happened, so it is
    /// not an error, but nothing can be read back by number.
    pub async fn add_version(
        &self,
        secret: &GcpSecretId,
        value: &SecretString,
    ) -> Result<Option<GcpVersion>, SecretsError> {
        let out = self
            .run(
                GcloudCommand::VersionsAdd,
                &[secret.as_str(), "--data-file=-", "--format=value(name)"],
                Some(value),
            )
            .await?;

        if out.status.success() {
            let stdout = String::from_utf8_lossy(&out.stdout);
            return Ok(GcpVersion::from_resource_name(stdout.trim()));
        }
        let stderr = String::from_utf8_lossy(&out.stderr);
        let stderr = stderr.trim();
        match classify(stderr) {
            Failure::NotFound => Err(self.missing_container(secret)),
            Failure::Denied => Err(self.denied(GcloudCommand::VersionsAdd, stderr)),
            Failure::Other => Err(self.failed(GcloudCommand::VersionsAdd, stderr)),
        }
    }

    /// Whether the secret exists at all, as opposed to existing with no
    /// version. A metadata read, which Secret Manager does not bill.
    pub async fn secret_exists(&self, secret: &GcpSecretId) -> Result<bool, SecretsError> {
        let out = self
            .run(
                GcloudCommand::SecretsDescribe,
                &[secret.as_str(), "--format=value(name)"],
                None,
            )
            .await?;
        if out.status.success() {
            return Ok(true);
        }
        let stderr = String::from_utf8_lossy(&out.stderr);
        let stderr = stderr.trim();
        match classify(stderr) {
            Failure::NotFound => Ok(false),
            Failure::Denied => Err(self.denied(GcloudCommand::SecretsDescribe, stderr)),
            Failure::Other => Err(self.failed(GcloudCommand::SecretsDescribe, stderr)),
        }
    }

    /// Every identity `gcloud` holds credentials for, for `trg doctor` to
    /// resolve the configured account against. Reads local state, so it
    /// answers without the network.
    pub async fn accounts(&self) -> Result<Vec<GcloudAccount>, SecretsError> {
        let out = self.run_global(GcloudCommand::AuthList, &["--format=json"]).await?;
        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr);
            return Err(SecretsError::Unavailable(format!(
                "gcloud auth list failed: {}",
                stderr.trim()
            )));
        }
        let stdout = String::from_utf8_lossy(&out.stdout);
        serde_json::from_str(&stdout)
            .map_err(|e| SecretsError::Unavailable(format!("gcloud auth list did not return valid JSON: {e}")))
    }

    /// One `secrets list` of at most one entry: the project answers, the
    /// identity may use Secret Manager in it, and nothing is read that was not
    /// already listable. Fails the same way for a project that does not exist
    /// and one this identity cannot see, which is as much as `gcloud` says.
    pub async fn probe_project(&self) -> Result<(), SecretsError> {
        let out = self
            .run(GcloudCommand::SecretsList, &["--limit=1", "--format=value(name)"], None)
            .await?;
        if out.status.success() {
            return Ok(());
        }
        let stderr = String::from_utf8_lossy(&out.stderr);
        let stderr = stderr.trim();
        match classify(stderr) {
            Failure::Denied => Err(self.denied(GcloudCommand::SecretsList, stderr)),
            _ => Err(self.failed(GcloudCommand::SecretsList, stderr)),
        }
    }

    pub(super) fn failed(&self, command: GcloudCommand, stderr: &str) -> SecretsError {
        SecretsError::Unavailable(format!(
            "gcloud {} failed (project `{}`): {stderr}",
            command.as_str(),
            self.project
        ))
    }

    pub(super) fn denied(&self, command: GcloudCommand, stderr: &str) -> SecretsError {
        SecretsError::PermissionDenied(format!(
            "gcloud {} was refused (project `{}`): {stderr}",
            command.as_str(),
            self.project
        ))
    }

    pub(super) fn malformed(&self, secret: &GcpSecretId, cause: &str) -> SecretsError {
        SecretsError::Malformed {
            path: secret.as_path(),
            cause: cause.to_string(),
            raw: None,
        }
    }

    pub(crate) fn missing_container(&self, secret: &GcpSecretId) -> SecretsError {
        SecretsError::MissingContainer {
            project: self.project.to_string(),
            secret: secret.to_string(),
        }
    }

    /// [`Self::run_global`] aimed at this backend's project and account.
    pub(super) async fn run(
        &self,
        command: GcloudCommand,
        args: &[&str],
        stdin: Option<&SecretString>,
    ) -> Result<std::process::Output, SecretsError> {
        let project = format!("--project={}", self.project);
        let mut all: Vec<String> = args.iter().map(|a| (*a).to_string()).collect();
        all.push(project);
        all.push(format!("--account={}", self.account));
        let all: Vec<&str> = all.iter().map(String::as_str).collect();
        self.invoke(command, &all, stdin).await
    }

    /// For the one command that is about the machine and not a project.
    pub(super) async fn run_global(
        &self,
        command: GcloudCommand,
        args: &[&str],
    ) -> Result<std::process::Output, SecretsError> {
        self.invoke(command, args, None).await
    }

    #[cfg_attr(
        dylint_lib = "trogon_dylint_lints",
        expect(
            discarded_error_source,
            reason = "SecretsError::Unavailable carries text only, and the credential file error renders its own cause in that text"
        )
    )]
    /// Runs `gcloud <command> <args> --quiet` under a CLI client span that
    /// names the subcommand and none of the arguments, which address the
    /// secret. The value, when there is one, goes in on stdin.
    pub(super) async fn invoke(
        &self,
        command: GcloudCommand,
        args: &[&str],
        stdin: Option<&SecretString>,
    ) -> Result<std::process::Output, SecretsError> {
        // `auth list` reads local state and uses no credential, so it needs no
        // verified identity, and `trg doctor` must be able to run it to report
        // a credential file that cannot be matched.
        let credential_file = match command {
            GcloudCommand::AuthList => None,
            _ => self
                .credential_file()
                .map_err(|e| SecretsError::Unavailable(e.to_string()))?,
        };
        let call = CliSpan::start(BackendKind::GcpSecretManager, "gcloud", command.as_str());
        let invocation = || format!("{} {}", command.as_str(), args.join(" "));

        let mut process = Command::new(&self.bin);
        process
            .args(command.words())
            .args(args)
            .args([QUIET, USER_OUTPUT, ERRORS_ONLY, NO_LOG_HTTP])
            .stdin(if stdin.is_some() {
                std::process::Stdio::piped()
            } else {
                std::process::Stdio::null()
            })
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true);
        for name in IDENTITY_OVERRIDES {
            match &credential_file {
                Some(file) if name == CREDENTIAL_FILE_OVERRIDE => process.env(name, file.path()),
                _ => process.env(name, ""),
            };
        }
        process.env(DISABLE_FILE_LOGGING.0, DISABLE_FILE_LOGGING.1);
        call.span().in_scope(|| propagation::inject_tokio_command(&mut process));

        let mut child = process.spawn().map_err(|e| {
            let error = SecretsError::Transport(format!("gcloud {}: {e}", invocation()));
            call.failed(error.error_type());
            error
        })?;
        call.spawned(child.id());

        // The value is written and the pipe closed before waiting, so `gcloud`
        // sees end of input and does not wait on a stream that never ends.
        // Writing is inside the timeout with the wait: a `gcloud` that stalls
        // before it reads leaves a value larger than the pipe unwritten, and a
        // timeout that began afterwards would never start.
        //
        // A broken pipe means `gcloud` exited without reading, as it does when
        // the secret is not there. Its exit status and stderr say why, so the
        // wait reports that instead of the pipe.
        let mut pipe = child.stdin.take();
        let exchange = async {
            if let (Some(value), Some(pipe)) = (stdin, pipe.as_mut()) {
                let wrote = async {
                    pipe.write_all(value.expose_secret().as_bytes()).await?;
                    pipe.shutdown().await
                }
                .await;
                match wrote {
                    Err(e) if e.kind() != std::io::ErrorKind::BrokenPipe => return Err(Exchange::Send(e)),
                    _ => {}
                }
            }
            drop(pipe.take());
            child.wait_with_output().await.map_err(Exchange::Wait)
        };
        let waited = tokio::time::timeout(self.timeout, exchange)
            .instrument(call.span().clone())
            .await;
        match waited {
            Ok(Ok(output)) => {
                call.exited(&output.status);
                Ok(output)
            }
            Ok(Err(Exchange::Send(e))) => {
                let error =
                    SecretsError::Transport(format!("gcloud {}: could not send the value: {e}", command.as_str()));
                call.failed(error.error_type());
                Err(error)
            }
            Ok(Err(Exchange::Wait(e))) => {
                let error = SecretsError::Transport(format!("gcloud {}: {e}", invocation()));
                call.failed(error.error_type());
                Err(error)
            }
            Err(_) => {
                call.failed(TIMEOUT);
                Err(SecretsError::Transport(format!(
                    "gcloud {} timed out after {:?}; is `gcloud` waiting on a reauthentication?",
                    command.as_str(),
                    self.timeout
                )))
            }
        }
    }
}
