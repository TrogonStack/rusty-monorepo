//! Lock files for installed skills: the project lock `trg.lock`, the global
//! `.skill-lock.json` shared with the upstream `skills` CLI, and the content hash both rely on.

pub mod atomic_write;
pub mod clone_roots;
pub mod content_hash;
pub mod dismissed_prompts;
pub mod error;
pub mod file_mutex;
pub mod global_lock;
pub mod global_lock_entry;
pub mod global_lock_store;
pub mod hash_scope;
pub mod hashed_file;
pub mod install_mode;
pub mod js_json;
pub mod legacy_hash;
pub mod local_source;
pub mod path_safety;
pub mod project_lock;
pub mod project_lock_entry;
pub mod project_lock_version;
pub mod scope;
pub mod skill_content;
pub mod skill_name;
pub mod skill_status;
pub mod source_type;
pub mod unverified_as_empty;
pub mod upstream_conversion_error;
pub mod upstream_lock;
pub mod upstream_lock_entry;
pub mod upstream_lock_version;
