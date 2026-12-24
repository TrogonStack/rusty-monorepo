#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Clone)]
pub struct OnePasswordBackend {
    pub(super) account: OpAccount,
    /// The `op` executable to drive. Held as data rather than hardcoded at the
    /// call site so tests can drive a scripted one and pin the exact argv.
    pub(super) bin: PathBuf,
    /// How long one `op` invocation gets; overridden in tests so a hung
    /// stub doesn't cost the suite real wall-clock time.
    pub(super) timeout: Duration,
}

impl OnePasswordBackend {
    pub fn new(account: OpAccount) -> Self {
        Self {
            account,
            bin: PathBuf::from("op"),
            timeout: OP_TIMEOUT,
        }
    }

    #[cfg(test)]
    pub(super) fn with_bin(account: &str, bin: impl AsRef<std::path::Path>) -> Self {
        Self {
            account: OpAccount::parse(account).expect("test account"),
            bin: bin.as_ref().to_path_buf(),
            timeout: OP_TIMEOUT,
        }
    }

    #[cfg(test)]
    pub(super) fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    pub fn account(&self) -> &OpAccount {
        &self.account
    }

    /// Where this backend puts things, phrased for a person reading command
    /// output. It lives beside the account it quotes so that renaming one
    /// cannot leave a copy of the other behind somewhere else in the tree.
    pub fn describe(&self) -> String {
        format!("1Password via `op` (account `{}`)", self.account)
    }

    /// Read every field of one item in a single `op item get`.
    ///
    /// The whole item rather than one field, because a config typically
    /// addresses several fields of the same item and each `op` invocation is
    /// a subprocess plus a round trip to the desktop app.
    pub async fn get_item(&self, item: &OnePasswordItem) -> Result<Option<OnePasswordItemFields>, SecretsError> {
        let out = self
            .run(
                OpCommand::ItemGet,
                &[
                    item.title().as_str(),
                    "--vault",
                    item.vault().as_str(),
                    "--format",
                    "json",
                    "--account",
                    self.account.as_str(),
                ],
            )
            .await?;

        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr);
            let stderr = stderr.trim();
            if stderr.contains("isn't an item in the") {
                return Ok(None);
            }
            return Err(self.failed(OpCommand::ItemGet, stderr));
        }

        let stdout = String::from_utf8_lossy(&out.stdout);
        OnePasswordItemFields::parse(item, &stdout).map(Some)
    }

    /// Read one reference with `op read`, for a reference whose value `op`
    /// derives (`?attribute=otp`, `?ssh-format=openssh`) and so is not among
    /// the fields `op item get` lists.
    ///
    /// One call per reference, because there is no item to share between
    /// them: each answer is computed by `op` for that reference alone.
    pub async fn read(&self, reference: &OnePasswordReference) -> Result<OpRead, SecretsError> {
        let out = self
            .run(
                OpCommand::Read,
                &[
                    &reference.to_string(),
                    "--no-newline",
                    "--account",
                    self.account.as_str(),
                ],
            )
            .await?;

        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr);
            let stderr = stderr.trim();
            if stderr.contains("isn't an item in the") {
                return Ok(OpRead::MissingItem);
            }
            if stderr.contains("does not have a field") {
                return Ok(OpRead::MissingField);
            }
            return Err(self.failed(OpCommand::Read, stderr));
        }

        Ok(OpRead::Value(SecretString::from(
            String::from_utf8_lossy(&out.stdout).into_owned(),
        )))
    }

    pub(super) fn failed(&self, command: OpCommand, stderr: &str) -> SecretsError {
        // `op` names neither the account it used nor the vaults that
        // account does have, so an address aimed at the wrong one of
        // several signed-in accounts otherwise reads as the vault having
        // vanished.
        let hint = if stderr.contains("isn't a vault in this account") {
            format!(" (account `{}`)", self.account)
        } else {
            String::new()
        };
        SecretsError::Unavailable(format!("op {} failed: {stderr}{hint}", command.as_str()))
    }

    /// Every account `op` on this machine can reach, for `trg doctor` to
    /// resolve the configured [`OpAccount`] against.
    ///
    /// Reads local `op` state, so it answers whether or not anything is
    /// unlocked — which is the point: "you named an account `op` has never
    /// heard of" and "that account is locked" are different problems with
    /// different remedies, and conflating them sends people to `op signin`
    /// for a typo.
    pub async fn accounts(&self) -> Result<Vec<SignedInAccount>, SecretsError> {
        let out = self.run(OpCommand::AccountList, &["--format", "json"]).await?;
        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr);
            return Err(SecretsError::Unavailable(format!(
                "op account list failed: {}",
                stderr.trim()
            )));
        }

        let stdout = String::from_utf8_lossy(&out.stdout);
        serde_json::from_str(&stdout)
            .map_err(|e| SecretsError::Unavailable(format!("op account list did not return valid JSON: {e}")))
    }

    /// Confirm the addressed account has a session that can actually read.
    ///
    /// See the module docs on why this is `op account get` and not
    /// `op whoami`.
    pub async fn current_account(&self) -> Result<CurrentAccount, SecretsError> {
        let out = self
            .run(
                OpCommand::AccountGet,
                &["--format", "json", "--account", self.account.as_str()],
            )
            .await?;
        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr);
            return Err(SecretsError::Unavailable(format!(
                "op account get failed: {}",
                stderr.trim()
            )));
        }

        let stdout = String::from_utf8_lossy(&out.stdout);
        serde_json::from_str(&stdout)
            .map_err(|e| SecretsError::Unavailable(format!("op account get did not return valid JSON: {e}")))
    }

    /// 1Password items are managed via the app or `op` CLI directly; `trg`
    /// only ever reads one that already exists.
    pub async fn set(&self, _path: &SecretPath, _map: &SecretMap) -> Result<(), SecretsError> {
        Err(SecretsError::Unsupported {
            kind: "onepassword",
            op: "put",
        })
    }

    /// See [`Self::set`] — nothing here is `trg`'s to remove.
    pub async fn delete(&self, _path: &SecretPath) -> Result<(), SecretsError> {
        Err(SecretsError::Unsupported {
            kind: "onepassword",
            op: "delete",
        })
    }

    /// See [`Self::set`] — enumerating would need a vault to scope to, which
    /// a bare prefix doesn't reliably carry, and there's no write side here to
    /// make listing useful anyway.
    pub async fn list(&self, _prefix: Option<&SecretPath>) -> Result<Vec<String>, SecretsError> {
        Err(SecretsError::Unsupported {
            kind: "onepassword",
            op: "list",
        })
    }

    /// Runs `op <command> --cache=false <args>` under a CLI client span that
    /// names the subcommand and none of the arguments, which address the item.
    ///
    /// `op` answers from a cache by default on Unix, and that cache lives in
    /// an `op daemon` the CLI spawns on its own and leaves running after this
    /// process is gone. Nothing here benefits from it: a backend reads an
    /// item once per `exec run`, and the daemon is where a macOS permission
    /// prompt nobody is watching for stalls a read, and where Linux collects
    /// zombies. Every call opts out so the only process `trg` is responsible
    /// for is the one it spawned.
    pub(super) async fn run(&self, command: OpCommand, args: &[&str]) -> Result<std::process::Output, SecretsError> {
        let call = CliSpan::start(BackendKind::OnePassword, "op", command.as_str());
        let invocation = || format!("{} {}", command.as_str(), args.join(" "));

        let mut process = Command::new(&self.bin);
        process
            .args(command.words())
            .arg(OP_NO_CACHE)
            .args(args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true);
        call.span().in_scope(|| propagation::inject_tokio_command(&mut process));

        let child = process.spawn().map_err(|e| {
            let error = SecretsError::Transport(format!("op {}: {e}", invocation()));
            call.failed(error.error_type());
            error
        })?;
        call.spawned(child.id());

        let waited = tokio::time::timeout(self.timeout, child.wait_with_output())
            .instrument(call.span().clone())
            .await;
        match waited {
            Ok(Ok(output)) => {
                call.exited(&output.status);
                Ok(output)
            }
            Ok(Err(e)) => {
                let error = SecretsError::Transport(format!("op {}: {e}", invocation()));
                call.failed(error.error_type());
                Err(error)
            }
            Err(_) => {
                call.failed(TIMEOUT);
                Err(SecretsError::Transport(format!(
                    "op {} timed out after {:?} — is the 1Password app unlocked?",
                    invocation(),
                    self.timeout
                )))
            }
        }
    }
}
