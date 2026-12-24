#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Clone)]
pub struct KeychainBackend {
    pub(super) service: String,
    /// The `security` executable to drive. Held as data rather than hardcoded
    /// at the call site so tests can drive a scripted one and pin the exact
    /// argv and the exact stderr tokens this backend keys off.
    pub(super) bin: PathBuf,
}

impl KeychainBackend {
    pub fn new(service: impl Into<String>) -> Self {
        Self {
            service: service.into(),
            bin: PathBuf::from(SECURITY_BIN),
        }
    }

    #[cfg(all(test, target_os = "macos"))]
    pub(super) fn with_bin(service: impl Into<String>, bin: impl AsRef<std::path::Path>) -> Self {
        Self {
            service: service.into(),
            bin: bin.as_ref().to_path_buf(),
        }
    }

    pub fn with_default_service() -> Self {
        Self::new(DEFAULT_SERVICE)
    }

    pub fn service(&self) -> &str {
        &self.service
    }

    /// Where this backend puts things, phrased for a person reading command
    /// output. It lives beside the service name it quotes so that renaming one
    /// cannot leave a copy of the other behind somewhere else in the tree.
    pub fn describe(&self) -> String {
        format!("the macOS Keychain (service `{}`)", self.service)
    }

    #[cfg_attr(
        dylint_lib = "trogon_dylint_lints",
        expect(
            discarded_error_source,
            reason = "The existing backend error model stores a display cause with separately redacted payloads; retaining typed sources requires a coordinated error-model migration"
        )
    )]
    pub async fn get(&self, path: &SecretPath) -> Result<Option<SecretMap>, SecretsError> {
        self.guard_platform()?;
        let out = self
            .run(
                "find-generic-password",
                &["-s", &self.service, "-a", path.as_str(), "-w"],
            )
            .await?;

        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr);
            if stderr.contains("could not be found") {
                return Ok(None);
            }
            return Err(classify(&stderr, "find-generic-password"));
        }

        let payload = String::from_utf8_lossy(&out.stdout);
        let payload = payload.trim_end_matches('\n').to_string();
        SecretMap::from_json(&payload)
            .map(Some)
            .map_err(|e| SecretsError::Malformed {
                path: path.clone(),
                cause: e.to_string(),
                raw: Some(SecretString::from(payload)),
            })
    }

    #[cfg_attr(
        dylint_lib = "trogon_dylint_lints",
        expect(
            discarded_error_source,
            reason = "The existing backend error model stores a display cause with separately redacted payloads; retaining typed sources requires a coordinated error-model migration"
        )
    )]
    pub async fn set(&self, path: &SecretPath, map: &SecretMap) -> Result<(), SecretsError> {
        self.guard_platform()?;
        let payload = map.to_json().map_err(|e| SecretsError::Malformed {
            path: path.clone(),
            cause: e.to_string(),
            raw: None,
        })?;

        let out = self
            .run(
                "add-generic-password",
                &["-U", "-A", "-s", &self.service, "-a", path.as_str(), "-w", &payload],
            )
            .await?;

        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr);
            return Err(classify(&stderr, "add-generic-password"));
        }
        Ok(())
    }

    pub async fn delete(&self, path: &SecretPath) -> Result<(), SecretsError> {
        self.guard_platform()?;
        let out = self
            .run("delete-generic-password", &["-s", &self.service, "-a", path.as_str()])
            .await?;

        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr);
            if stderr.contains("could not be found") {
                return Ok(());
            }
            return Err(classify(&stderr, "delete-generic-password"));
        }
        Ok(())
    }

    /// Enumerating a keychain service requires `dump-keychain`, which prompts
    /// for the keychain password once per item and defeats the whole point of
    /// the `-A` ACL above.
    pub async fn list(&self, _prefix: Option<&SecretPath>) -> Result<Vec<String>, SecretsError> {
        Err(SecretsError::Unsupported {
            kind: "keychain",
            op: "list",
        })
    }

    pub(super) fn guard_platform(&self) -> Result<(), SecretsError> {
        if cfg!(target_os = "macos") {
            Ok(())
        } else {
            Err(SecretsError::Unavailable(
                "the keychain backend is available only on macOS".to_string(),
            ))
        }
    }

    /// Runs `security <operation> <args>` under a CLI client span that names
    /// the operation and none of the arguments, which carry the account and,
    /// for `add-generic-password`, the payload itself.
    pub(super) async fn run(
        &self,
        operation: &'static str,
        args: &[&str],
    ) -> Result<std::process::Output, SecretsError> {
        let call = CliSpan::start(BackendKind::Keychain, "security", operation);
        let mut command = Command::new(&self.bin);
        command
            .arg(operation)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        call.span().in_scope(|| propagation::inject_tokio_command(&mut command));

        let result = async {
            let child = command.spawn()?;
            call.spawned(child.id());
            child.wait_with_output().await
        }
        .instrument(call.span().clone())
        .await;

        match result {
            Ok(output) => {
                call.exited(&output.status);
                Ok(output)
            }
            Err(e) => {
                let error = SecretsError::Transport(format!("security {operation}: {e}"));
                call.failed(error.error_type());
                Err(error)
            }
        }
    }
}
