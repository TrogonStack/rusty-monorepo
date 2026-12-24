#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Secret var values already read out of their backends.
///
/// Resolution is split in two because a backend read is a network call that
/// wants a token and can be refused, while [`VarSource::Env`] is a memory
/// lookup. Fetching first, in one batch, keeps the number of round trips to
/// one per distinct path no matter how many vars reference it.
#[derive(Debug, Default)]
pub struct FetchedSecrets {
    pub(super) values: HashMap<SecretRead, SecretString>,
    pub(super) answered_by: HashMap<SecretRead, String>,
}

impl FetchedSecrets {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, read: impl Into<SecretRead>, value: SecretString) {
        self.values.insert(read.into(), value);
    }

    pub fn get(&self, read: &SecretRead) -> Option<&SecretString> {
        self.values.get(read)
    }

    /// Noted only for a read that listed fallbacks, because for any other the
    /// answer can only have come from its one address.
    pub fn record_answered_by(&mut self, read: SecretRead, backend: String) {
        self.answered_by.insert(read, backend);
    }

    pub fn answered_by(&self, read: &SecretRead) -> Option<&str> {
        self.answered_by.get(read).map(String::as_str)
    }

    pub fn len(&self) -> usize {
        self.values.len()
    }

    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }
}
