#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// A secret declaration exactly as the file spelled it, before anything knows
/// which backend it names.
///
/// The address is already one of the three vocabularies, because that much
/// does not depend on the backend: a partial or blended table is refused by
/// the parser. What stays open is whether the named backend speaks that
/// vocabulary, and that is not known until the whole document has been read,
/// since the `[secrets.backends]` table may well be written below the server
/// that uses it. Resolution into a [`SecretVar`] is the second phase.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Hash)]
#[serde(try_from = "RawSecretVarFields")]
pub struct RawSecretVar {
    /// The `[secrets.backends.<name>]` entry to read from, named here rather
    /// than inherited from the server, so a var says where it comes from
    /// without the reader tracing it through anything.
    pub backend: String,
    pub address: RawAddress,
}

impl TryFrom<RawSecretVarFields> for RawSecretVar {
    type Error = AddressShapeError;

    fn try_from(fields: RawSecretVarFields) -> Result<Self, Self::Error> {
        let address = RawAddress::from_parts(
            &fields.backend,
            fields.path,
            fields.key,
            fields.reference,
            fields.secret,
        )?;
        Ok(Self {
            backend: fields.backend,
            address,
        })
    }
}

impl RawSecretVar {
    pub fn new(backend: String, address: RawAddress) -> Self {
        Self { backend, address }
    }

    /// A declaration addressed by path and key.
    ///
    /// For callers that only know that shape.
    pub fn path_key(backend: String, path: &SecretPath, key: &SecretKey) -> Self {
        Self::new(
            backend,
            RawAddress::PathKey {
                path: path.as_str().to_string(),
                key: key.as_str().to_string(),
            },
        )
    }

    /// The inline table that declares this var in a `vars` table, so the
    /// address just written and the address that will be read cannot be
    /// spelled differently.
    ///
    /// Escaped because a path may hold a character that would otherwise end
    /// the TOML string early.
    pub fn declaration(&self) -> String {
        let mut out = format!("{{ backend = {}", toml_basic_string(&self.backend));
        for (field, value) in self.address.fields() {
            out.push_str(&format!(", {field} = {}", toml_basic_string(value)));
        }
        out.push_str(" }");
        out
    }
}

impl fmt::Display for RawSecretVar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "backend `{}`", self.backend)?;
        match &self.address {
            RawAddress::Reference(value) | RawAddress::Secret(value) => write!(f, " at `{value}`"),
            RawAddress::PathKey { path, key } => write!(f, " at `{path}`, key `{key}`"),
        }
    }
}
