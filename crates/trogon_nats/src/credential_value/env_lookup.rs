#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum EnvLookupError {
    #[error("variable is not present")]
    NotPresent,
    #[error("variable is not valid Unicode")]
    NotUnicode,
}
