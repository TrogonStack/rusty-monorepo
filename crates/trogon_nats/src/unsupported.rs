/// A standard connection variable that is set but that this crate cannot honor,
/// such as `NATS_CONTEXT`. It carries the variable name and never its value.
/// Connecting reports it instead of ignoring the variable and reaching a
/// different server than the one the environment describes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnsupportedVariable(pub &'static str);
