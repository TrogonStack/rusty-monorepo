#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// The `-O` options of a sign, validated.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SignOptions {
    pub(super) hash: HashAlgorithm,
    pub(super) raw: Vec<String>,
}

impl SignOptions {
    pub fn parse(options: impl IntoIterator<Item = String>) -> Result<Self, RequestError> {
        let mut parsed = Self::default();
        for option in options {
            match option.split_once('=') {
                Some(("hashalg", name)) => {
                    parsed.hash =
                        HashAlgorithm::parse(name).ok_or_else(|| RequestError::UnsupportedHash(name.to_string()))?;
                }
                _ => return Err(RequestError::InvalidOption(option)),
            }
            parsed.raw.push(option);
        }
        Ok(parsed)
    }

    pub fn hash(&self) -> HashAlgorithm {
        self.hash
    }

    /// The options as given, to hand on to `ssh-keygen`.
    pub fn raw(&self) -> &[String] {
        &self.raw
    }
}
