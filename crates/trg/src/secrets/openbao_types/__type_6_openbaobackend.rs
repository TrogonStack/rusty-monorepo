#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Clone)]
pub struct OpenBaoBackend {
    pub(super) client: reqwest::Client,
    pub(super) addr: String,
    pub(super) server: ServerAddress,
    pub(super) mount: String,
    pub(super) path_prefix: String,
    pub(super) owner: String,
    pub(super) machine_id: Option<String>,
    pub(super) token: TokenSource,
}

impl OpenBaoBackend {
    #[cfg_attr(
        dylint_lib = "trogon_dylint_lints",
        expect(
            discarded_error_source,
            reason = "Malformed backend URLs are classified as scheme validation failures under the established configuration error contract"
        )
    )]
    pub fn new(settings: OpenBaoSettings) -> Result<Self, OpenBaoBuildError> {
        let addr = settings.addr.trim_end_matches('/').to_string();
        if !(addr.starts_with("http://") || addr.starts_with("https://")) {
            return Err(OpenBaoBuildError::Scheme(settings.addr));
        }
        let parsed = reqwest::Url::parse(&addr).map_err(|_| OpenBaoBuildError::Scheme(settings.addr.clone()))?;
        if !carries_a_token_safely(&parsed) {
            return Err(OpenBaoBuildError::Insecure(settings.addr));
        }

        // These are what a URL is built out of, so they are checked here
        // rather than at the first secret operation, when the config that
        // spelled them is no longer in view.
        check_segment("mount", &settings.mount)?;
        check_segment("owner", &settings.owner)?;
        if let Some(id) = &settings.machine_id {
            check_segment("machine_id", id)?;
        }
        // Trimmed before checking, so a leading or trailing slash is a
        // spelling of the same prefix, but an interior empty segment is not.
        let path_prefix = settings.path_prefix.trim_matches('/').to_string();
        if !path_prefix.is_empty() {
            for segment in path_prefix.split('/') {
                check_segment("path_prefix", segment)?;
            }
        }

        // Both budgets are explicit: an unreachable backend inside a headless
        // `trg mcp proxy` child surfaces only as MCP error -32000, so a hang is
        // the failure mode this design is most exposed to.
        let connect = settings.timeout.min(Duration::from_millis(DEFAULT_CONNECT_TIMEOUT_MS));
        let builder = reqwest::Client::builder()
            .connect_timeout(connect)
            .timeout(settings.timeout)
            .redirect(only_this_origin(&parsed));

        let client = trusting_only(builder, settings.ca_cert_file.as_deref())?
            .build()
            .map_err(OpenBaoBuildError::Client)?;

        Ok(Self {
            client,
            addr,
            server: ServerAddress::of(&parsed),
            mount: settings.mount,
            path_prefix,
            owner: settings.owner,
            machine_id: settings.machine_id,
            token: settings.token,
        })
    }

    pub fn addr(&self) -> &str {
        &self.addr
    }

    pub fn mount(&self) -> &str {
        &self.mount
    }

    /// Where this backend puts things, phrased for a person reading command
    /// output. It lives beside the address and mount it quotes so that
    /// renaming one cannot leave a copy of the other behind somewhere else in
    /// the tree.
    pub fn describe(&self) -> String {
        format!("OpenBao at {} (mount `{}`)", self.addr, self.mount)
    }

    pub fn owner(&self) -> &str {
        &self.owner
    }

    /// Where the token comes from, for reporting. Never the token itself.
    pub fn token_source(&self) -> &TokenSource {
        &self.token
    }

    /// Whether the configured token can be read at all, discarding it.
    ///
    /// The value never leaves this method, so a caller can report that the
    /// source works without ever holding what it produced.
    pub fn token_is_readable(&self) -> Result<(), TokenError> {
        self.read_token().map(|_| ())
    }

    /// What the instance says about itself.
    ///
    /// `sys/health` takes no token, so it answers even when the token is
    /// rejected, which is what separates an instance that is down from one
    /// that will not talk to this caller.
    ///
    /// It also reports state through the status code rather than through
    /// failure: `429` is an unsealed standby, `473` a DR secondary, `501`
    /// uninitialized, `503` sealed. Treating those as errors would report a
    /// perfectly healthy standby as unreachable, so only a transport failure
    /// is an error here.
    pub async fn health(&self) -> Result<Health, SecretsError> {
        let call = HttpSpan::start(BackendKind::Openbao, &reqwest::Method::GET, HEALTH_ROUTE, &self.server);
        let path = SecretPath::parse("sys/health").expect("static path is valid");
        let result = async {
            let response = self
                .client
                .get(format!("{}/v1/sys/health", self.addr))
                .send()
                .await
                .map_err(|e| self.transport_error(&path, &e))?;

            let status = response.status();
            call.responded(status);
            // A body that never finished arriving is a transport failure, not a
            // health report the instance got wrong.
            let body = response.text().await.map_err(|e| self.transport_error(&path, &e))?;

            serde_json::from_str(&body).map_err(|e| SecretsError::Malformed {
                path: path.clone(),
                cause: format!(
                    "`sys/health` answered {} with something other than a health report: {e}",
                    status.as_u16()
                ),
                raw: None,
            })
        }
        .instrument(call.span().clone())
        .await;

        // Health reports state through its status (`429` standby, `503`
        // sealed), so only a failure to get a report marks the span failed.
        if let Err(e) = &result {
            call.failed(e.error_type());
        }
        result
    }

    pub fn machine_id(&self) -> Option<&str> {
        self.machine_id.as_deref()
    }

    /// Where the OAuth credentials for one server live.
    ///
    /// Shared across machines unless `machine_id` says otherwise, because
    /// reaching one credential from everywhere is the reason to leave the
    /// Keychain at all. Isolation is the opt-in: a provider that rotates
    /// refresh tokens and detects replay will revoke the whole grant when two
    /// machines refresh the same one, and `machine_id` is how you avoid that.
    ///
    /// Turning `machine_id` on or off relocates this path, so a credential
    /// written under the other layout would otherwise go quiet: the new path
    /// misses, the old payload is still sitting there, and every server asks
    /// for a fresh login. This path carries no version segment of its own;
    /// instead, the OAuth credential store reads this path as the primary
    /// and falls back to [`Self::shared_credential_path`] when the primary
    /// is empty. A version segment was deliberately avoided: it invites an
    /// open-ended ladder, one probe per layout that ever existed, and leaves
    /// a miss indistinguishable from a first-time login. Only two layouts
    /// are reachable here, so a single fallback closes the set for good.
    ///
    /// That fallback stays read-only. Copying the shared credential into the
    /// machine-scoped path would leave the shared one readable, so both
    /// machines would go on refreshing the same grant, which is the replay
    /// `machine_id` was set to prevent; moving it would break the machine
    /// that did not run the migration. The store reads it and says so
    /// instead, leaving the person to re-authorize once when it suits them,
    /// rather than at the moment they edited their config.
    pub fn credential_path(&self, server: &str) -> String {
        match &self.machine_id {
            Some(id) => format!("mcp/{id}/{server}"),
            None => format!("mcp/{server}"),
        }
    }

    /// The pre-`machine_id` shared path for this server, to fall back onto
    /// when the machine-scoped primary is empty.
    ///
    /// `None` when no `machine_id` is configured: then [`Self::credential_path`]
    /// already returns this same shared path, and there is nothing left to
    /// fall back onto.
    pub fn shared_credential_path(&self, server: &str) -> Option<String> {
        self.machine_id.is_some().then(|| format!("mcp/{server}"))
    }

    /// Everything this backend stores lives under `path_prefix`, then
    /// `owner`.
    ///
    /// Kept apart from the configured `path_prefix` so an error about an
    /// unaddressable prefix can still name the key that was written.
    /// The subtree every path is resolved under, which is what `list` scopes
    /// to and therefore what a reader needs to see to know where they are.
    pub fn storage_prefix(&self) -> String {
        if self.path_prefix.is_empty() {
            return self.owner.clone();
        }
        format!("{}/{}", self.path_prefix, self.owner)
    }

    /// The prefix `credential_path` writes under, for error messages.
    pub(super) fn credential_root(&self) -> String {
        match &self.machine_id {
            Some(id) => format!("{}/{}/mcp/{id}/", self.mount, self.storage_prefix()),
            None => format!("{}/{}/mcp/", self.mount, self.storage_prefix()),
        }
    }

    /// The `bao` command that removes one of this backend's secrets, fully
    /// qualified with `mount` and [`Self::storage_prefix`].
    ///
    /// A [`SecretPath`] is backend-relative on purpose, so it is never enough
    /// on its own to address a command at the operator's shell: the same
    /// relative path lives at a different fully-qualified address in every
    /// mount and subtree. Only the backend that laid the tree out can close
    /// that gap, which is why this lives beside [`Self::storage_prefix`]
    /// rather than being reconstructed wherever a command wants to print one.
    pub fn removal_command(&self, path: &SecretPath) -> String {
        format!("bao kv metadata delete {}/{}/{path}", self.mount, self.storage_prefix())
    }

    /// Whether a server name can address this backend at all.
    ///
    /// Checked when the path is built rather than when it is first used, so a
    /// name that cannot work fails while the user is looking at their config.
    pub fn check_server_name(&self, server: &str) -> Result<(), String> {
        if server.is_empty() || !server.bytes().all(is_path_byte) {
            return Err(format!(
                "a server stored in OpenBao must be named with [A-Za-z0-9._-], because the name \
                 becomes a path segment at `{}`",
                self.credential_root()
            ));
        }
        Ok(())
    }

    pub async fn get(&self, path: &SecretPath) -> Result<Option<SecretMap>, SecretsError> {
        let url = self.data_url(path)?;
        let read = self
            .exchange(
                reqwest::Method::GET,
                DATA_ROUTE,
                &url,
                path,
                None,
                Absence::IsAMiss,
                |body| {
                    let read: Envelope<ReadPayload> =
                        serde_json::from_value(body).map_err(|e| SecretsError::Malformed {
                            path: path.clone(),
                            cause: format!("response is not a KV v2 read: {e}"),
                            raw: None,
                        })?;

                    // Defensive. A soft-deleted version answers 404 with a null
                    // `data`, which `read_body` already turns into a miss, so this
                    // only catches a 200 shaped the same way.
                    let Some(data) = read.data.data else {
                        return Ok(None);
                    };

                    map_from_json(&data, path).map(Some)
                },
            )
            .await?;

        Ok(read.flatten())
    }

    #[cfg_attr(
        dylint_lib = "trogon_dylint_lints",
        expect(
            discarded_error_source,
            reason = "The existing backend error model stores a display cause with separately redacted payloads; retaining typed sources requires a coordinated error-model migration"
        )
    )]
    pub async fn set(&self, path: &SecretPath, map: &SecretMap) -> Result<(), SecretsError> {
        let url = self.data_url(path)?;
        let mut data = Map::new();
        for key in map.sorted_keys() {
            let value = map.get(key).expect("key came from this map");
            data.insert(
                key.as_str().to_string(),
                Value::String(value.expose_secret().to_string()),
            );
        }
        let body = serde_json::to_value(Envelope { data }).map_err(|e| SecretsError::Malformed {
            path: path.clone(),
            cause: e.to_string(),
            raw: None,
        })?;

        self.exchange(
            reqwest::Method::POST,
            DATA_ROUTE,
            &url,
            path,
            Some(body),
            Absence::IsAFailure,
            Ok,
        )
        .await?;
        Ok(())
    }

    pub async fn delete(&self, path: &SecretPath) -> Result<(), SecretsError> {
        let url = self.metadata_url(path)?;
        self.exchange(
            reqwest::Method::DELETE,
            METADATA_ROUTE,
            &url,
            path,
            None,
            Absence::IsAMiss,
            Ok,
        )
        .await?;
        Ok(())
    }

    pub async fn list(&self, prefix: Option<&SecretPath>) -> Result<Vec<String>, SecretsError> {
        let full = match prefix {
            Some(p) => self.full_path(p)?,
            None => self.storage_prefix(),
        };
        let url = format!("{}/v1/{}/metadata/{full}", self.addr, self.mount);
        let anchor = prefix.cloned().unwrap_or_else(|| prefix_anchor(&self.storage_prefix()));

        let method = reqwest::Method::from_bytes(b"LIST").expect("LIST is a valid method token");
        let Some(listing) = self
            .exchange(method, METADATA_ROUTE, &url, &anchor, None, Absence::IsAMiss, |body| {
                let listing: Envelope<ListPayload> =
                    serde_json::from_value(body).map_err(|e| SecretsError::Malformed {
                        path: anchor.clone(),
                        cause: format!("response is not a KV v2 listing: {e}"),
                        raw: None,
                    })?;
                Ok(listing)
            })
            .await?
        else {
            return Ok(Vec::new());
        };

        let mut out = listing.data.keys;
        out.sort();
        Ok(out)
    }

    pub(super) fn data_url(&self, path: &SecretPath) -> Result<String, SecretsError> {
        Ok(format!(
            "{}/v1/{}/data/{}",
            self.addr,
            self.mount,
            self.full_path(path)?
        ))
    }

    pub(super) fn metadata_url(&self, path: &SecretPath) -> Result<String, SecretsError> {
        Ok(format!(
            "{}/v1/{}/metadata/{}",
            self.addr,
            self.mount,
            self.full_path(path)?
        ))
    }

    /// The prefix-joined path, checked against what is safe to put in a URL.
    ///
    /// [`SecretPath`] accepts anything a Keychain account attribute accepts,
    /// including spaces and non-ASCII, so the narrower rule is applied here at
    /// the backend that needs it rather than being imposed on every backend.
    pub(super) fn full_path(&self, path: &SecretPath) -> Result<String, SecretsError> {
        let full = path.with_prefix(&self.storage_prefix());
        for segment in full.split('/') {
            if !is_addressable_segment(segment) {
                return Err(SecretsError::Unauthorized {
                    path: path.clone(),
                    cause: format!(
                        "`{full}` is not addressable in OpenBao: each segment must match \
                         [A-Za-z0-9._-] and be neither empty, `.`, nor `..`"
                    ),
                });
            }
        }
        Ok(full)
    }

    /// Read the token afresh, so `bao login` recovers a running process.
    pub(super) fn read_token(&self) -> Result<SecretString, TokenError> {
        match &self.token {
            TokenSource::Var(source) => Ok(SecretString::from(
                source.resolve_bootstrap(&FetchedSecrets::new())?.trim().to_string(),
            )),
            TokenSource::File(path) => read_token_file(path),
        }
    }

    /// One request and its classified answer, under an HTTP client span that
    /// covers reading the body, validating it against the KV v2 shape the
    /// caller expects, and the round trip itself. `validate` runs inside the
    /// span so a 200 with an invalid envelope or a non-string secret value
    /// finishes the span failed rather than succeeding before the caller
    /// discovers the problem.
    #[allow(clippy::too_many_arguments)]
    pub(super) async fn exchange<T>(
        &self,
        method: reqwest::Method,
        route: UrlTemplate,
        url: &str,
        path: &SecretPath,
        body: Option<Value>,
        absence: Absence,
        validate: impl FnOnce(Value) -> Result<T, SecretsError>,
    ) -> Result<Option<T>, SecretsError> {
        let call = HttpSpan::start(BackendKind::Openbao, &method, route, &self.server);
        let mut answered = None;
        let result = async {
            let response = self.send(method, url, path, body).await?;
            answered = Some(response.status());
            call.responded(response.status());
            match self.read_body(response, path, absence).await? {
                Some(body) => validate(body).map(Some),
                None => Ok(None),
            }
        }
        .instrument(call.span().clone())
        .await;
        call.finish(answered, &result);
        result
    }

    pub(super) async fn send(
        &self,
        method: reqwest::Method,
        url: &str,
        path: &SecretPath,
        body: Option<Value>,
    ) -> Result<reqwest::Response, SecretsError> {
        let token = self.read_token()?;
        let mut request = self
            .client
            .request(method, url)
            .header("X-Vault-Token", token.expose_secret());
        if let Some(body) = body {
            request = request.json(&body);
        }

        request.send().await.map_err(|e| self.transport_error(path, &e))
    }

    pub(super) fn transport_error(&self, path: &SecretPath, e: &reqwest::Error) -> SecretsError {
        if e.is_timeout() {
            return SecretsError::Unavailable(format!(
                "OpenBao at {} did not answer in time while reading `{path}`",
                self.addr
            ));
        }
        if e.is_connect() {
            return SecretsError::Unavailable(format!("could not connect to OpenBao at {}", self.addr));
        }
        SecretsError::Transport(format!("OpenBao at {}: {}", self.addr, with_causes(e)))
    }

    /// Classify the response. `Ok(None)` is the "no such secret" case, which
    /// every caller turns into its own empty answer.
    #[cfg_attr(
        dylint_lib = "trogon_dylint_lints",
        expect(
            discarded_error_source,
            reason = "The existing backend error model stores a display cause with separately redacted payloads; retaining typed sources requires a coordinated error-model migration"
        )
    )]
    pub(super) async fn read_body(
        &self,
        response: reqwest::Response,
        path: &SecretPath,
        absence: Absence,
    ) -> Result<Option<Value>, SecretsError> {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();

        if status.is_success() {
            if body.trim().is_empty() {
                return Ok(None);
            }
            return serde_json::from_str(&body)
                .map(Some)
                .map_err(|e| SecretsError::Malformed {
                    path: path.clone(),
                    cause: e.to_string(),
                    raw: None,
                });
        }

        let errors = ErrorBody::of(&body);

        match status.as_u16() {
            // Both a missing secret and a missing mount answer 404; only the
            // body separates a miss from a misconfiguration.
            404 if errors.is_empty() => match absence {
                Absence::IsAMiss => Ok(None),
                Absence::IsAFailure => Err(SecretsError::Unavailable(format!(
                    "OpenBao at {} answered `404` with no error to report, so nothing was \
                     stored: check that `{}` is a KV v2 mount and that `addr` names OpenBao \
                     itself rather than something standing in front of it",
                    self.addr, self.mount
                ))),
            },
            404 => Err(SecretsError::Unavailable(format!(
                "OpenBao at {} has no `{}` mount, or it is not a KV v2 mount: {}",
                self.addr,
                self.mount,
                errors.join("; ")
            ))),
            401 | 403 => Err(SecretsError::Unauthorized {
                path: path.clone(),
                cause: format!(
                    "OpenBao rejected the token ({}); run `bao login` and retry",
                    join_or(&errors, "permission denied")
                ),
            }),
            503 => Err(SecretsError::Unavailable(format!(
                "OpenBao at {} is sealed or standby: {}",
                self.addr,
                join_or(&errors, "service unavailable")
            ))),
            // Reached only when the redirect policy refused to follow, since
            // a redirect within the configured origin is followed before the
            // response gets here.
            other if (300..400).contains(&other) => Err(SecretsError::Transport(format!(
                "OpenBao at {} redirected {other} to a different origin, and the token is not \
                 sent anywhere but `addr`. Point `addr` at the active node or at a load balancer \
                 in front of the cluster.",
                self.addr
            ))),
            other => Err(SecretsError::Transport(format!(
                "OpenBao at {} answered {other}: {}",
                self.addr,
                join_or(&errors, "no error detail")
            ))),
        }
    }
}
