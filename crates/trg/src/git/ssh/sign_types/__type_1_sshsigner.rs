#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

pub struct SshSigner {
    pub(super) signers: Signers,
    pub(super) registry: Registry,
}

impl SshSigner {
    pub fn new(signers: Signers, registry: Registry) -> Self {
        Self { signers, registry }
    }

    pub fn load(config_path: &Path) -> Result<Self, ConfigError> {
        let (signers, secrets) = config::load_signers(config_path)?;
        Ok(Self::new(signers, Registry::new(secrets)))
    }

    /// Sign every file of the request, each to its own `<file>.sig`.
    pub async fn sign(&self, request: &SignRequest) -> Result<(), SignError> {
        let key_file = KeyFile::read(&request.key_file)?;
        let signer = self.signers.select(key_file.key())?;
        for file in &request.files {
            self.sign_file(signer, &key_file, request, file).await?;
        }
        Ok(())
    }

    pub(super) async fn sign_file(
        &self,
        signer: &Signer,
        key_file: &KeyFile,
        request: &SignRequest,
        file: &Path,
    ) -> Result<(), SignError> {
        let message = read_input(file)?;
        let output = signature_path(file);
        if output.exists() && !overwrite_approved(&output) {
            return Ok(());
        }

        let span = tracing::info_span!(
            "sign git ssh signature",
            { GIT_SSH_SIGNER_NAME } = signer.name().as_str(),
            { SECRETS_ANSWERED_BY } = Empty,
            { SECRETS_FALLBACK_USED } = Empty,
            "error.type" = Empty,
            "otel.status_code" = Empty,
        );
        let result = self
            .walk(signer, key_file, request, file, &output, &message, &span)
            .instrument(span.clone())
            .await;
        if let Err(e) = &result {
            record_error(&span, e.error_type());
        }
        result
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) async fn walk(
        &self,
        signer: &Signer,
        key_file: &KeyFile,
        request: &SignRequest,
        file: &Path,
        output: &Path,
        message: &[u8],
        span: &tracing::Span,
    ) -> Result<(), SignError> {
        let mut attempts: Vec<String> = Vec::new();
        for (index, address) in signer.addresses().enumerate() {
            let attempt = match address {
                SignerAddress::Transit(transit) => self.transit(signer, transit, request, file, output, message).await,
                SignerAddress::SshAgent(socket) => {
                    agent_attempt(socket.path(), signer, key_file, request, message, output)
                }
            };
            match attempt {
                Attempt::Signed => {
                    span.record(SECRETS_ANSWERED_BY, address.label());
                    span.record(SECRETS_FALLBACK_USED, index > 0);
                    if index > 0 {
                        say(&fallback_notice(signer, address, &attempts));
                    }
                    return Ok(());
                }
                Attempt::Declined(why) => attempts.push(format!("{}: {why}", address.describe())),
                Attempt::Stopped(cause) => {
                    return Err(SignError::Stopped {
                        signer: signer.name().to_string(),
                        address: address.describe(),
                        cause,
                    })
                }
            }
        }
        Err(SignError::Exhausted {
            signer: signer.name().to_string(),
            attempts,
        })
    }

    pub(super) async fn transit(
        &self,
        signer: &Signer,
        address: &TransitAddress,
        request: &SignRequest,
        file: &Path,
        output: &Path,
        message: &[u8],
    ) -> Attempt {
        let backend = match self.registry.resolve(&address.backend) {
            Ok(Backend::OpenBao(backend)) => backend,
            Ok(_) => return Attempt::Stopped(format!("backend `{}` is not an openbao backend", address.backend)),
            Err(e) if e.allows_fallback() => return Attempt::Declined(e.to_string()),
            Err(e) => return Attempt::Stopped(e.to_string()),
        };

        match check_key(&backend, address, signer.public_key()).await {
            Ok(()) => {}
            Err(attempt) => return attempt,
        }

        say(&format!("Signing file {}", file.display()));
        let data = sshsig::signed_data(&request.namespace, request.options.hash(), message);
        let raw = match backend
            .transit_sign(
                address.mount.as_str(),
                address.key.as_str(),
                &data,
                transit_key::sign_parameters(signer.public_key()),
            )
            .await
        {
            Ok(raw) => raw,
            Err(e) => return classify(&e),
        };
        let signature = match Signature::new(signer.public_key(), &raw) {
            Ok(signature) => signature,
            Err(e) => return Attempt::Stopped(e.to_string()),
        };
        if !sshsig::verify(signer.public_key(), &data, &signature) {
            return Attempt::Stopped(
                "the signature Transit returned does not verify against the signer's `public_key`, so it was not written"
                    .to_string(),
            );
        }
        let armored = sshsig::armor(
            signer.public_key(),
            &request.namespace,
            request.options.hash(),
            &signature,
        );
        match write_signature(output, &armored) {
            Ok(()) => {
                say(&format!("Write signature to {}", output.display()));
                Attempt::Signed
            }
            Err(e) => Attempt::Stopped(
                SignError::Output {
                    path: output.to_path_buf(),
                    source: e,
                }
                .to_string(),
            ),
        }
    }
}
