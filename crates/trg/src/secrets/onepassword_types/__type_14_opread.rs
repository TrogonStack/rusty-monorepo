#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// What `op read` answered for one reference.
///
/// The two misses stay apart because the remedies differ: an item that is not
/// there is created, while a field that is not on an item that is there is a
/// typo in the reference.
#[derive(Debug)]
pub enum OpRead {
    Value(SecretString),
    MissingItem,
    MissingField,
}
