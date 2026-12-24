//! Environment access that can be replaced in tests and embedding applications.

use std::env::VarError;

#[cfg(feature = "test-support")]
mod test_support;

#[cfg(feature = "test-support")]
pub use test_support::InMemoryEnv;

/// Reads environment values by name.
pub trait ReadEnv {
    /// Returns the value of `name`, or [`VarError::NotPresent`] when unset.
    fn var(&self, name: &str) -> Result<String, VarError>;
}

/// Reads the process environment.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemEnv;

impl ReadEnv for SystemEnv {
    #[inline]
    fn var(&self, name: &str) -> Result<String, VarError> {
        std::env::var(name)
    }
}
