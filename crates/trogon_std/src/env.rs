//! Environment access that can be replaced in tests and embedding applications.

use std::collections::HashMap;
use std::env::VarError;
use std::hash::BuildHasher;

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

impl<S: BuildHasher> ReadEnv for HashMap<String, String, S> {
    #[inline]
    fn var(&self, name: &str) -> Result<String, VarError> {
        self.get(name).cloned().ok_or(VarError::NotPresent)
    }
}

impl<T: ReadEnv + ?Sized> ReadEnv for &T {
    #[inline]
    fn var(&self, name: &str) -> Result<String, VarError> {
        (**self).var(name)
    }
}

/// An isolated environment for tests and embedding applications.
#[cfg(feature = "test-support")]
#[derive(Debug, Clone, Default)]
pub struct InMemoryEnv {
    values: HashMap<String, String>,
}

#[cfg(feature = "test-support")]
impl InMemoryEnv {
    /// Creates an empty environment.
    #[inline]
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets an environment value.
    #[inline]
    pub fn set(&mut self, name: impl Into<String>, value: impl Into<String>) {
        self.values.insert(name.into(), value.into());
    }

    /// Removes an environment value and returns the previous value, if any.
    #[inline]
    pub fn remove(&mut self, name: &str) -> Option<String> {
        self.values.remove(name)
    }
}

#[cfg(feature = "test-support")]
impl ReadEnv for InMemoryEnv {
    #[inline]
    fn var(&self, name: &str) -> Result<String, VarError> {
        self.values.get(name).cloned().ok_or(VarError::NotPresent)
    }
}

#[cfg(test)]
mod tests {
    use super::{ReadEnv, SystemEnv};
    use std::collections::HashMap;

    #[test]
    fn system_env_is_a_zero_sized_process_adapter() {
        assert_eq!(std::mem::size_of::<SystemEnv>(), 0);
    }

    #[test]
    fn map_env_returns_values_and_reports_missing_names() {
        let env = HashMap::from([(String::from("VALUE"), String::from("present"))]);
        assert_eq!(env.var("VALUE").expect("value"), "present");
        assert!(matches!(env.var("MISSING"), Err(std::env::VarError::NotPresent)));
    }

    #[cfg(feature = "test-support")]
    #[test]
    fn in_memory_env_can_be_mutated_without_process_state() {
        let mut env = super::InMemoryEnv::new();
        env.set("VALUE", "present");
        assert_eq!(env.var("VALUE").expect("value"), "present");
        assert_eq!(env.remove("VALUE").as_deref(), Some("present"));
        assert!(matches!(env.var("VALUE"), Err(std::env::VarError::NotPresent)));
    }
}
