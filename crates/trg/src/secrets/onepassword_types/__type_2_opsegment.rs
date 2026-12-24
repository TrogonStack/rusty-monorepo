#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// One `/`-separated piece of an `op://` reference.
///
/// One type for all four pieces because the grammar validates them
/// identically; which piece a value is, is carried by the field holding it
/// and by [`OnePasswordReference`]'s accessors, not by a fourfold repetition
/// of the same newtype.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct OpSegment(pub(super) String);

impl OpSegment {
    pub(super) fn parse(raw: &str, reference: &str) -> Result<Self, OpReferenceError> {
        if raw.is_empty() {
            return Err(OpReferenceError::EmptySegment(reference.to_string()));
        }
        Ok(Self(raw.to_string()))
    }

    /// Like [`Self::parse`], plus a check that `op` cannot mistake this
    /// segment for a flag. Only the vault and the item/title go through this:
    /// they are the two segments [`OnePasswordBackend::get_item`] hands to
    /// `op` as argv, unlike the section and field, which are matched against
    /// JSON `op` already returned and so cannot be confused for a flag no
    /// matter what they start with.
    pub(super) fn parse_argv(raw: &str, reference: &str, part: OpReferencePart) -> Result<Self, OpReferenceError> {
        let segment = Self::parse(raw, reference)?;
        if raw.starts_with('-') {
            return Err(OpReferenceError::Dash {
                reference: reference.to_string(),
                part,
            });
        }
        Ok(segment)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for OpSegment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl fmt::Debug for OpSegment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "OpSegment({:?})", self.0)
    }
}
