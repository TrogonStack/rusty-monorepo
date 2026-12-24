#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// The declared backends, resolved by name on demand.
///
/// Resolution is lazy on purpose: a machine that has `BAO_ADDR` unset should
/// still be able to use an unrelated keychain-backed server, so declaring a
/// backend costs nothing until something addresses it. It is still built once
/// per process, never per operation.
#[derive(Debug, Default, Clone)]
pub struct Registry {
    pub(super) declared: HashMap<String, BackendConfig>,
    pub(super) mirrors: BTreeMap<MirrorName, MirrorConfig>,
    pub(super) named: BTreeMap<SecretName, NamedSecretConfig>,
}

impl Registry {
    pub fn new(section: SecretsSection) -> Self {
        Self {
            declared: section.backends,
            mirrors: section.mirrors,
            named: section.vars,
        }
    }

    pub(super) fn section(&self) -> SecretsSection {
        SecretsSection {
            backends: self.declared.clone(),
            mirrors: self.mirrors.clone(),
            vars: self.named.clone(),
        }
    }

    /// The declared mirrors, checked against the declared backends.
    pub fn mirrors(&self) -> Result<Vec<Mirror>, MirrorConfigError> {
        self.section().resolve_mirrors()
    }

    /// What a `[secrets.vars.<name>]` table asks to be read.
    pub fn named_read(&self, name: &SecretName) -> Result<SecretRead, NamedSecretError> {
        self.section().resolve_named(name)
    }

    pub fn is_empty(&self) -> bool {
        self.declared.is_empty()
    }

    /// The `kind` a declared backend was given, whether or not it builds.
    pub fn kind_of(&self, name: &str) -> Option<BackendKind> {
        self.declared.get(name).map(BackendConfig::kind)
    }

    /// Declared backend names, sorted.
    pub fn declared(&self) -> Vec<&str> {
        let mut names: Vec<&str> = self.declared.keys().map(String::as_str).collect();
        names.sort_unstable();
        names
    }

    /// Declared backend names, sorted, for error messages.
    pub fn names(&self) -> String {
        self.declared().join(", ")
    }

    pub fn resolve(&self, name: &str) -> Result<Backend, BackendError> {
        let Some(config) = self.declared.get(name) else {
            if self.declared.is_empty() {
                return Err(BackendError::NoneDeclared { name: name.to_string() });
            }
            return Err(BackendError::Unknown {
                name: name.to_string(),
                declared: self.names(),
            });
        };
        build(name, config)
    }

    /// The backend a server gets when it names none.
    ///
    /// This is what every macOS user had before `[secrets]` existed, so an
    /// existing config keeps working untouched and existing keychain items stay
    /// addressable. It is a default, not a fallback: nothing falls back to it
    /// when a named backend fails.
    pub fn default_backend() -> Backend {
        Backend::Keychain(KeychainBackend::with_default_service())
    }

    /// The backend one MCP server addresses.
    pub fn for_server(&self, server: &str, declared: Option<&str>) -> Result<Backend, ServerBackendError> {
        match declared {
            None => Ok(Self::default_backend()),
            Some(name) => self.resolve(name).map_err(|cause| ServerBackendError {
                server: server.to_string(),
                backend: name.to_string(),
                cause: Box::new(cause),
            }),
        }
    }
}
