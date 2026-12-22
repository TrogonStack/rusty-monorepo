use std::collections::HashMap;
use std::env::VarError;
use std::hash::BuildHasher;

/// Where environment variables are read from, so configuration can be resolved
/// against the process environment or an in-memory map.
pub trait ReadEnv {
    /// Returns the value of `name`, or [`VarError::NotPresent`] when unset.
    fn var(&self, name: &str) -> Result<String, VarError>;
}

/// The process environment.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemEnv;

impl ReadEnv for SystemEnv {
    fn var(&self, name: &str) -> Result<String, VarError> {
        std::env::var(name)
    }
}

impl<S: BuildHasher> ReadEnv for HashMap<String, String, S> {
    fn var(&self, name: &str) -> Result<String, VarError> {
        self.get(name).cloned().ok_or(VarError::NotPresent)
    }
}

impl<T: ReadEnv + ?Sized> ReadEnv for &T {
    fn var(&self, name: &str) -> Result<String, VarError> {
        (**self).var(name)
    }
}

#[cfg(test)]
mod tests;
