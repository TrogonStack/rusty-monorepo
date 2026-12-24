#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct MockSet {
    pub servers: BTreeMap<ServerName, BTreeMap<ToolName, MockDeclaration>>,
}

impl MockSet {
    pub fn is_empty(&self) -> bool {
        self.servers.is_empty()
    }

    pub fn server_names(&self) -> impl Iterator<Item = &ServerName> {
        self.servers.keys()
    }

    pub fn tools_for(&self, server: &ServerName) -> Option<&BTreeMap<ToolName, MockDeclaration>> {
        self.servers.get(server)
    }

    /// A stable digest of the fully resolved set: after suite/per-case override merging and
    /// after `{{file:...}}` substitution. Hashing the resolved structure, rather than raw
    /// file bytes, means a file a mock references by `{{file:...}}` also participates: the
    /// mock's own text did not change, but the answer a run gets from it did.
    pub fn content_hash(&self) -> String {
        let json = serde_json::to_string(self).expect("MockSet serializes");
        let mut hasher = Sha256::new();
        hasher.update(json.as_bytes());
        format!("sha256:{}", hex_encode(hasher.finalize()))
    }
}
