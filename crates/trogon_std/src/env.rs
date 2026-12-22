//! Environment access that can be replaced in tests and embedding applications.

use std::collections::HashMap;
use std::env::VarError;
use std::hash::BuildHasher;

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
}
