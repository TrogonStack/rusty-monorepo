#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// One value in a secrets backend, addressed the way that backend addresses
/// things.
///
/// A declaration is the secret's whole identity and names nothing about who
/// reads it, so the same inline table can be pasted into as many servers as
/// need that value.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SecretVar {
    pub(super) backend: String,
    pub(super) address: SecretAddress,
}

impl SecretVar {
    pub fn new(backend: String, address: SecretAddress) -> Self {
        Self { backend, address }
    }

    /// Resolve a raw declaration against the backends the document declares.
    ///
    /// The kind of the named backend is what decides which addressing fields
    /// are required, which is why this cannot happen while deserialising a
    /// single table.
    pub fn resolve(raw: &RawSecretVar, secrets: &SecretsSection, site: VarSite) -> Result<Self, SecretVarError> {
        let Some(kind) = secrets.kind_of(&raw.backend) else {
            let declared = secrets.declared_names();
            return Err(if declared.is_empty() {
                SecretVarError::NoBackendsDeclared {
                    site,
                    backend: raw.backend.clone(),
                }
            } else {
                SecretVarError::UnknownBackend {
                    site,
                    backend: raw.backend.clone(),
                    declared: declared.join(", "),
                }
            });
        };

        Self::resolve_at(kind, raw, site)
    }

    /// The same, against a kind the caller has already looked up.
    ///
    /// `trg secret` names a backend the registry resolved rather than a
    /// `[secrets.backends]` table it can hand over, and the rule about which
    /// vocabulary that backend speaks has to be the same one either way, or
    /// a var that loads would be refused on the command line.
    pub fn resolve_at(kind: BackendKind, raw: &RawSecretVar, site: VarSite) -> Result<Self, SecretVarError> {
        let address = parse_address(kind, raw, &site)?;
        Ok(Self {
            backend: raw.backend.clone(),
            address,
        })
    }

    pub fn backend(&self) -> &str {
        &self.backend
    }

    pub fn address(&self) -> &SecretAddress {
        &self.address
    }

    /// The `trg secret put` invocation that would write this var, so an error
    /// about a missing one can hand back the fix rather than describe it.
    ///
    /// `None` for a backend `trg` cannot write to: offering a command that is
    /// guaranteed to fail is worse than offering nothing, because it sends
    /// someone to fix the wrong thing.
    ///
    /// Quoted, because a path is allowed a space and a command offered as the
    /// fix has to survive being pasted.
    pub fn put_command(&self) -> Option<String> {
        if !self.address.backend_kind().is_writable() {
            return None;
        }
        if let SecretAddress::GcpSecretManager(r) = &self.address {
            return Some(format!(
                "trg secret put --backend {} --secret {}",
                crate::shell::quote_for_shell(&self.backend),
                crate::shell::quote_for_shell(r.secret().as_str())
            ));
        }
        let (path, key) = self.address.path_key()?;
        let q = crate::shell::quote_for_shell;
        Some(format!(
            "trg secret put --backend {} --path {} --key {}",
            q(&self.backend),
            q(path.as_str()),
            q(key.as_str())
        ))
    }

    /// The inline table that declares this var in a server's `vars`.
    ///
    /// Rendered through [`RawSecretVar`], the shape the file actually holds,
    /// so what is offered here is by construction what the loader will accept
    /// back.
    pub fn declaration(&self) -> String {
        self.as_raw().declaration()
    }

    pub(super) fn as_raw(&self) -> RawSecretVar {
        let address = match &self.address {
            SecretAddress::Keychain(r) => RawAddress::PathKey {
                path: r.path().as_str().to_string(),
                key: r.key().as_str().to_string(),
            },
            SecretAddress::Openbao(r) => RawAddress::PathKey {
                path: r.path().as_str().to_string(),
                key: r.key().as_str().to_string(),
            },
            SecretAddress::GcpSecretManager(r) => RawAddress::Secret(r.secret().as_str().to_string()),
            SecretAddress::OnePassword(r) => RawAddress::Reference(r.to_string()),
        };
        RawSecretVar::new(self.backend.clone(), address)
    }
}

impl fmt::Display for SecretVar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} from backend `{}`", self.address, self.backend)
    }
}
