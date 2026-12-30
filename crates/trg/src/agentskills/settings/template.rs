use super::config_scope::ConfigScope;
use super::constants;

/// The commented starter file `config init` writes for a scope.
pub fn starter(scope: ConfigScope) -> &'static str {
    match scope {
        ConfigScope::Local => constants::LOCAL,
        ConfigScope::Global => constants::GLOBAL,
    }
}
