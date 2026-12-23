use super::agent_names::closest_known_agents;
use super::audit_exclusion::AuditExclusion;
use super::choice::Choice;
use super::duplicate_policy::DuplicatePolicy;
use super::edit_error::EditError;
use super::exclude_pattern::ExcludePattern;
use super::gitignore_mode::GitignoreMode;
use super::install_mode::InstallMode;
use super::install_scope::InstallScope;
use super::key::ConfigKey;
use super::max_index_size::MaxIndexSize;
use super::submodule_policy::SubmodulePolicy;
use super::suggest::closest;
use super::symlink_policy::SymlinkPolicy;
use crate::agentskills::agent_registry::agent_id::AgentId;

/// Names a setting, or says which ones were meant.
pub fn resolve_key(text: &str) -> Result<ConfigKey, EditError> {
    ConfigKey::parse(text).ok_or_else(|| EditError::UnknownKey {
        key: text.to_string(),
        suggestions: closest(text, &ConfigKey::names())
            .into_iter()
            .map(str::to_string)
            .collect(),
    })
}

/// Turns what was typed after `config set <key>` into the value stored in the file.
pub fn parse_value(key: ConfigKey, values: &[String]) -> Result<toml_edit::Value, EditError> {
    if values.is_empty() {
        return Err(EditError::RequiresValue {
            key: key.name().to_string(),
        });
    }
    match key {
        ConfigKey::Scope => choice::<InstallScope>(key, values),
        ConfigKey::Mode => choice::<InstallMode>(key, values),
        ConfigKey::Duplicates => choice::<DuplicatePolicy>(key, values),
        ConfigKey::Symlinks => choice::<SymlinkPolicy>(key, values),
        ConfigKey::GitSubmodules => choice::<SubmodulePolicy>(key, values),
        ConfigKey::Lockfile
        | ConfigKey::Audit
        | ConfigKey::AuditEnabled
        | ConfigKey::FullDepth
        | ConfigKey::IncludeInternal => boolean(key, values),
        ConfigKey::Gitignore => {
            let text = single(key, values)?;
            GitignoreMode::from_input(text)
                .map(GitignoreMode::to_edit_value)
                .ok_or_else(|| invalid(format!("{key} must be {}", GitignoreMode::EXPECTED)))
        }
        ConfigKey::AuditExclude => {
            let entries = unique(
                list_items(values)
                    .filter_map(|item| AuditExclusion::parse(&item))
                    .map(|e| e.as_str().to_string()),
            );
            non_empty(key, entries, "one or more owner/repo or owner/repo@skill entries")
        }
        ConfigKey::Exclude => {
            let patterns = unique(values.iter().flat_map(|value| ExcludePattern::split(value)));
            non_empty(key, patterns, "one or more skill names or glob patterns")
        }
        ConfigKey::AgentsInclude | ConfigKey::AgentsExclude | ConfigKey::AgentsDefault => agents(key, values),
        ConfigKey::WellKnownMaxIndexSize => {
            let text = single(key, values)?;
            MaxIndexSize::from_input(text)
                .map(|size| size.to_edit_value())
                .ok_or_else(|| invalid(format!("{key} must be {}", MaxIndexSize::EXPECTED)))
        }
    }
}

fn invalid(message: String) -> EditError {
    EditError::InvalidValue { message }
}

fn single(key: ConfigKey, values: &[String]) -> Result<&str, EditError> {
    match values {
        [only] => Ok(only.as_str()),
        _ => Err(invalid(format!("{key} takes a single value"))),
    }
}

fn choice<C: Choice>(key: ConfigKey, values: &[String]) -> Result<toml_edit::Value, EditError> {
    let text = single(key, values)?;
    C::parse(text)
        .map(|choice| choice.name().into())
        .ok_or_else(|| invalid(format!("{key} must be {}", C::expected())))
}

fn boolean(key: ConfigKey, values: &[String]) -> Result<toml_edit::Value, EditError> {
    let text = single(key, values)?;
    match text.to_lowercase().as_str() {
        "true" | "1" | "yes" => Ok(true.into()),
        "false" | "0" | "no" => Ok(false.into()),
        _ => Err(invalid(format!("{key} must be 'true' or 'false'"))),
    }
}

fn list_items(values: &[String]) -> impl Iterator<Item = String> + '_ {
    values
        .iter()
        .flat_map(|value| value.split(|c: char| c == ',' || c.is_whitespace()))
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(str::to_string)
}

fn unique(items: impl Iterator<Item = String>) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    for item in items {
        if !seen.contains(&item) {
            seen.push(item);
        }
    }
    seen
}

fn non_empty(key: ConfigKey, items: Vec<String>, expected: &str) -> Result<toml_edit::Value, EditError> {
    if items.is_empty() {
        return Err(invalid(format!("{key} requires {expected}")));
    }
    Ok(array(items))
}

fn array(items: Vec<String>) -> toml_edit::Value {
    items.into_iter().collect::<toml_edit::Array>().into()
}

fn agents(key: ConfigKey, values: &[String]) -> Result<toml_edit::Value, EditError> {
    let items = unique(list_items(values));
    if items.is_empty() {
        return non_empty(key, items, "one or more valid agent ids");
    }
    let invalid_ids: Vec<String> = items
        .iter()
        .filter(|id| AgentId::from_slug(id).is_none())
        .cloned()
        .collect();
    if invalid_ids.is_empty() {
        return Ok(array(items));
    }
    let suggestions = unique(
        invalid_ids
            .iter()
            .flat_map(|id| closest_known_agents(id))
            .map(str::to_string),
    );
    Err(EditError::InvalidAgents {
        invalid: invalid_ids,
        suggestions,
    })
}
