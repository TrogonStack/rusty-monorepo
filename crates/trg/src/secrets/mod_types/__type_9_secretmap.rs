#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// The map stored at one [`SecretPath`].
///
/// `Debug` prints key names and redacts every value, and there is deliberately
/// no `Display`, so a stray `{:?}` in a log line cannot leak a secret.
#[derive(Clone, Default)]
pub struct SecretMap(pub(super) HashMap<SecretKey, SecretString>);

impl SecretMap {
    pub fn new() -> Self {
        Self(HashMap::new())
    }

    pub fn insert(&mut self, key: SecretKey, value: SecretString) {
        self.0.insert(key, value);
    }

    pub fn remove(&mut self, key: &SecretKey) -> Option<SecretString> {
        self.0.remove(key)
    }

    pub fn get(&self, key: &SecretKey) -> Option<&SecretString> {
        self.0.get(key)
    }

    pub fn contains_key(&self, key: &SecretKey) -> bool {
        self.0.contains_key(key)
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Key names in sorted order, so output and tests are deterministic.
    pub fn sorted_keys(&self) -> Vec<&SecretKey> {
        let mut keys: Vec<_> = self.0.keys().collect();
        keys.sort();
        keys
    }

    /// Encode as a flat JSON object. This is the on-disk payload for backends
    /// that store one opaque blob per path, such as the Keychain.
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        let plain: HashMap<&str, &str> = self.0.iter().map(|(k, v)| (k.as_str(), v.expose_secret())).collect();
        serde_json::to_string(&plain)
    }

    /// Decode the payload written by [`SecretMap::to_json`].
    pub fn from_json(raw: &str) -> Result<Self, serde_json::Error> {
        let plain: HashMap<String, String> = serde_json::from_str(raw)?;
        let mut map = Self::new();
        for (k, v) in plain {
            // A key that round-trips out of storage was validated on the way
            // in; anything unparseable is a corrupt payload, not a new key.
            if let Ok(key) = SecretKey::parse(&k) {
                map.insert(key, SecretString::from(v));
            }
        }
        Ok(map)
    }
}

impl fmt::Debug for SecretMap {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut out = f.debug_struct("SecretMap");
        for key in self.sorted_keys() {
            out.field(key.as_str(), &"<redacted>");
        }
        out.finish()
    }
}
