//! Settings for `trg ai skills`, layered from the global config and the
//! project's own `.config/trg/config.toml`.

pub mod agent_id;
pub mod audit_exclusion;
pub mod choice;
pub mod config_document;
pub mod config_file;
pub mod config_lock;
pub mod config_scope;
mod constants;
pub mod duplicate_policy;
pub mod edit_error;
pub mod effective_setting;
pub mod error;
pub mod exclude_pattern;
pub mod gitignore_mode;
pub mod install_mode;
pub mod install_scope;
pub mod key;
pub mod layer;
pub mod loaded_settings;
pub mod location;
pub mod max_index_size;
pub mod origin;
pub mod project_root;
pub mod selection;
pub mod setting_input;
pub mod skills_settings;
pub mod submodule_policy;
pub mod suggest;
pub mod symlink_policy;
pub mod template;
pub mod warning;

#[cfg(test)]
mod tests;
