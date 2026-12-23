use super::ReadEnv;
use std::collections::HashMap;
use std::env::VarError;

/// An isolated environment for tests and embedding applications.
#[derive(Debug, Clone, Default)]
pub struct InMemoryEnv {
    values: HashMap<String, String>,
}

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

impl ReadEnv for InMemoryEnv {
    #[inline]
    fn var(&self, name: &str) -> Result<String, VarError> {
        self.values.get(name).cloned().ok_or(VarError::NotPresent)
    }
}

#[cfg(test)]
mod tests {
    use super::InMemoryEnv;
    use crate::env::ReadEnv;

    #[test]
    fn in_memory_env_can_be_mutated_without_process_state() {
        let mut env = InMemoryEnv::new();
        env.set("VALUE", "present");
        assert_eq!(env.var("VALUE").expect("value"), "present");
        assert_eq!(env.remove("VALUE").as_deref(), Some("present"));
        assert!(matches!(env.var("VALUE"), Err(std::env::VarError::NotPresent)));
    }
}
