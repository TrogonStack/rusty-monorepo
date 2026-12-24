#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Every backend kind, dispatched statically.
#[derive(Clone)]
pub enum Backend {
    Keychain(KeychainBackend),
    OpenBao(OpenBaoBackend),
    OnePassword(OnePasswordBackend),
    Gcp(GcpBackend),
    #[cfg(test)]
    Fake(fake::FakeBackend),
}

impl Backend {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Keychain(_) => "keychain",
            Self::OpenBao(_) => "openbao",
            Self::OnePassword(_) => "onepassword",
            Self::Gcp(_) => "gcp_secret_manager",
            #[cfg(test)]
            Self::Fake(_) => "fake",
        }
    }

    /// User-facing description of where this backend puts things, for command
    /// output that used to name one backend's storage whatever the config
    /// actually selected.
    ///
    /// Each backend phrases its own: the wording quotes settings only that
    /// backend owns, so keeping it here would put a second copy of every such
    /// string one rename away from disagreeing with the first.
    pub fn describe(&self) -> String {
        match self {
            Self::Keychain(b) => b.describe(),
            Self::OpenBao(b) => b.describe(),
            Self::OnePassword(b) => b.describe(),
            Self::Gcp(b) => b.describe(),
            #[cfg(test)]
            Self::Fake(_) => "an in-memory fake".to_string(),
        }
    }

    /// Where this backend keeps the OAuth credentials for one MCP server.
    ///
    /// The layout is the backend's own concern: the Keychain is already scoped
    /// to one machine and one login keychain, so it keeps addressing items by
    /// bare server name and existing items stay readable. OpenBao is shared
    /// across machines, so it scopes the path per machine.
    pub fn credential_path(&self, server: &str) -> Result<SecretPath, CredentialPathError> {
        match self {
            Self::OpenBao(b) => {
                b.check_server_name(server)
                    .map_err(|reason| CredentialPathError::Name {
                        name: server.to_string(),
                        kind: "openbao",
                        reason,
                    })?;
                Ok(SecretPath::parse(&b.credential_path(server))?)
            }
            Self::Keychain(_) => Ok(SecretPath::parse(server)?),
            // A bare server name has no vault to live in, and guessing one
            // would silently address the wrong item. There is no derivable
            // default the way OpenBao derives a path from a machine id.
            Self::OnePassword(_) => Err(CredentialPathError::Name {
                name: server.to_string(),
                kind: "onepassword",
                reason: "a 1Password path needs a vault, which a bare server name does not carry".to_string(),
            }),
            // The same: a bare server name is not a Secret Manager secret id,
            // and one secret holds one value where credentials are a map.
            Self::Gcp(_) => Err(CredentialPathError::Name {
                name: server.to_string(),
                kind: "gcp_secret_manager",
                reason: "a Secret Manager secret holds one value, and OAuth credentials are a map of them".to_string(),
            }),
            #[cfg(test)]
            Self::Fake(_) => Ok(SecretPath::parse(server)?),
        }
    }

    /// Where this backend's pre-`machine_id` shared credential for one server
    /// would live, if this backend has two reachable layouts at all.
    ///
    /// Only OpenBao does: the Keychain and 1Password have never had a
    /// `machine_id`-scoped layout to fall back from, so they answer `None`.
    pub fn shared_credential_path(&self, server: &str) -> Result<Option<SecretPath>, CredentialPathError> {
        match self {
            Self::OpenBao(b) => {
                b.check_server_name(server)
                    .map_err(|reason| CredentialPathError::Name {
                        name: server.to_string(),
                        kind: "openbao",
                        reason,
                    })?;
                Ok(match b.shared_credential_path(server) {
                    Some(path) => Some(SecretPath::parse(&path)?),
                    None => None,
                })
            }
            Self::Keychain(_) | Self::OnePassword(_) | Self::Gcp(_) => Ok(None),
            #[cfg(test)]
            Self::Fake(_) => Ok(None),
        }
    }

    /// The operator-facing command that removes one secret from this backend,
    /// or `None` for a backend with no such command to give.
    ///
    /// Only OpenBao has an out-of-band removal path for `trg` to point at:
    /// the Keychain and 1Password are removed through their own tools, not a
    /// command `trg` can print. The backend that owns the path layout renders
    /// the string, since a `SecretPath` alone is backend-relative and cannot
    /// be pasted into a shell as-is.
    pub fn removal_command(&self, path: &SecretPath) -> Option<String> {
        match self {
            Self::OpenBao(b) => Some(b.removal_command(path)),
            Self::Keychain(_) | Self::OnePassword(_) | Self::Gcp(_) => None,
            #[cfg(test)]
            Self::Fake(_) => None,
        }
    }

    /// Read one 1Password item, the unit that backend answers in.
    ///
    /// Deliberately not folded into [`Self::get`]: no other backend has
    /// items, and a kind that cannot answer says so rather than pretending
    /// the address means something to it. Config load already refuses a var
    /// addressed for the wrong kind, so this arm is the belt to that braces.
    pub async fn get_item(&self, item: &OnePasswordItem) -> Result<Option<OnePasswordItemFields>, SecretsError> {
        match self {
            Self::OnePassword(b) => b.get_item(item).await,
            #[cfg(test)]
            Self::Fake(b) => b.get_item(item).await,
            other => Err(SecretsError::Unsupported {
                kind: other.kind(),
                op: "item get",
            }),
        }
    }

    /// Read one reference whose value `op` derives, which an item read does
    /// not list. Kept apart from [`Self::get_item`] for the same reason: no
    /// other backend answers it.
    pub async fn read(&self, reference: &OnePasswordReference) -> Result<OpRead, SecretsError> {
        match self {
            Self::OnePassword(b) => b.read(reference).await,
            #[cfg(test)]
            Self::Fake(b) => b.read(reference).await,
            other => Err(SecretsError::Unsupported {
                kind: other.kind(),
                op: "read",
            }),
        }
    }

    /// Read the `latest` version of one Secret Manager secret, or `None` when
    /// it has no version to read.
    ///
    /// Like [`Self::get_item`], a method of its own: a secret is one value and
    /// not a map, so it has no honest answer in terms of [`SecretMap`].
    pub async fn get_secret(&self, secret: &GcpSecretId) -> Result<Option<SecretString>, SecretsError> {
        match self {
            Self::Gcp(b) => b.get_latest(secret).await,
            other => Err(SecretsError::Unsupported {
                kind: other.kind(),
                op: "secret get",
            }),
        }
    }

    /// Add a version to a Secret Manager secret that already exists.
    ///
    /// Answers with the version created, which a readback can name.
    pub async fn add_secret_version(
        &self,
        secret: &GcpSecretId,
        value: &SecretString,
    ) -> Result<Option<GcpVersion>, SecretsError> {
        match self {
            Self::Gcp(b) => b.add_version(secret, value).await,
            other => Err(SecretsError::Unsupported {
                kind: other.kind(),
                op: "secret version add",
            }),
        }
    }

    /// Read one version of a Secret Manager secret by its number.
    pub async fn get_secret_version(
        &self,
        secret: &GcpSecretId,
        version: &GcpVersion,
    ) -> Result<Option<SecretString>, SecretsError> {
        match self {
            Self::Gcp(b) => b.get_version(secret, version).await,
            other => Err(SecretsError::Unsupported {
                kind: other.kind(),
                op: "secret get",
            }),
        }
    }

    /// The error for writing to a Secret Manager secret that is not there.
    pub fn missing_container(&self, secret: &GcpSecretId) -> SecretsError {
        match self {
            Self::Gcp(b) => b.missing_container(secret),
            other => SecretsError::Unsupported {
                kind: other.kind(),
                op: "secret describe",
            },
        }
    }

    /// Whether a Secret Manager secret exists, whether or not it has a version.
    pub async fn secret_exists(&self, secret: &GcpSecretId) -> Result<bool, SecretsError> {
        match self {
            Self::Gcp(b) => b.secret_exists(secret).await,
            other => Err(SecretsError::Unsupported {
                kind: other.kind(),
                op: "secret describe",
            }),
        }
    }

    /// Read the map of values at one path.
    ///
    /// 1Password is not addressed this way and has no arm here: an item is
    /// read through [`Self::get_item`], and the OAuth credential store, the
    /// only caller that reaches a backend by a path it derived rather than one
    /// a var spelled, is already closed to that kind by
    /// [`Self::credential_path`].
    pub async fn get(&self, path: &SecretPath) -> Result<Option<SecretMap>, SecretsError> {
        match self {
            Self::Keychain(b) => b.get(path).await,
            Self::OpenBao(b) => b.get(path).await,
            #[cfg(test)]
            Self::Fake(b) => b.get(path).await,
            other => Err(SecretsError::Unsupported {
                kind: other.kind(),
                op: "get by path",
            }),
        }
    }

    pub async fn set(&self, path: &SecretPath, map: &SecretMap) -> Result<(), SecretsError> {
        match self {
            Self::Keychain(b) => b.set(path, map).await,
            Self::OpenBao(b) => b.set(path, map).await,
            Self::OnePassword(b) => b.set(path, map).await,
            Self::Gcp(_) => Err(SecretsError::Unsupported {
                kind: "gcp_secret_manager",
                op: "put by path",
            }),
            #[cfg(test)]
            Self::Fake(b) => b.set(path, map).await,
        }
    }

    pub async fn delete(&self, path: &SecretPath) -> Result<(), SecretsError> {
        match self {
            Self::Keychain(b) => b.delete(path).await,
            Self::OpenBao(b) => b.delete(path).await,
            Self::OnePassword(b) => b.delete(path).await,
            Self::Gcp(_) => Err(SecretsError::Unsupported {
                kind: "gcp_secret_manager",
                op: "delete",
            }),
            #[cfg(test)]
            Self::Fake(b) => b.delete(path).await,
        }
    }

    pub async fn list(&self, prefix: Option<&SecretPath>) -> Result<Vec<String>, SecretsError> {
        match self {
            Self::Keychain(b) => b.list(prefix).await,
            Self::OpenBao(b) => b.list(prefix).await,
            Self::OnePassword(b) => b.list(prefix).await,
            Self::Gcp(_) => Err(SecretsError::Unsupported {
                kind: "gcp_secret_manager",
                op: "list",
            }),
            #[cfg(test)]
            Self::Fake(b) => b.list(prefix).await,
        }
    }
}

impl fmt::Debug for Backend {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Backend({})", self.kind())
    }
}
