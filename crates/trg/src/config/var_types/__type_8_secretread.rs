#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// One value, and the addresses it may be read from, in order.
///
/// A plain `{ backend, ... }` declaration is a read with nothing after the
/// first address. `fallbacks = [...]` on that declaration is the opt-in for
/// more: each entry is a full [`SecretVar`], because a 1Password reference and
/// an OpenBao path and key are shaped differently and there is no address both
/// could share.
///
/// This is the only type a fallback exists on, and nothing `trg` writes is
/// one. Credentials are written through a backend named by a bare string, and
/// `trg secret put` takes a single address, so a write that quietly lands in
/// the second of two stores is not a state these types can express.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SecretRead {
    pub(super) primary: SecretVar,
    pub(super) fallbacks: Vec<SecretVar>,
}

impl SecretRead {
    pub fn single(primary: SecretVar) -> Self {
        Self {
            primary,
            fallbacks: Vec::new(),
        }
    }

    /// `None` for an empty list, which is a read of nothing.
    pub fn with_fallbacks(primary: SecretVar, fallbacks: Vec<SecretVar>) -> Self {
        Self { primary, fallbacks }
    }

    pub fn from_addresses(vars: Vec<SecretVar>) -> Option<Self> {
        let mut vars = vars.into_iter();
        let primary = vars.next()?;
        Some(Self {
            primary,
            fallbacks: vars.collect(),
        })
    }

    pub fn primary(&self) -> &SecretVar {
        &self.primary
    }

    pub fn fallbacks(&self) -> &[SecretVar] {
        &self.fallbacks
    }

    pub fn has_fallbacks(&self) -> bool {
        !self.fallbacks.is_empty()
    }
}

impl From<SecretVar> for SecretRead {
    fn from(primary: SecretVar) -> Self {
        Self::single(primary)
    }
}

impl fmt::Display for SecretRead {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.primary)?;
        for (i, fallback) in self.fallbacks.iter().enumerate() {
            let lead = if i == 0 { ", falling back to" } else { ", then" };
            write!(f, "{lead} {fallback}")?;
        }
        Ok(())
    }
}
