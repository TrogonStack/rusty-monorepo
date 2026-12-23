use std::path::Path;

use toml_edit::{DocumentMut, Item, Table, TableLike, Value};

use super::constants::SKILLS_TABLE;
use super::error::SettingsError;
use super::key::ConfigKey;

/// A config file's text, edited in place so comments and the other tables the
/// file carries survive a `config set` or `config unset`.
pub struct ConfigDocument {
    document: DocumentMut,
}

impl ConfigDocument {
    pub fn parse(text: &str, path: &Path) -> Result<Self, SettingsError> {
        text.parse::<DocumentMut>()
            .map(|document| Self { document })
            .map_err(|error| SettingsError::Parse {
                path: path.to_path_buf(),
                source: Box::new(error),
            })
    }

    pub fn render(&self) -> String {
        self.document.to_string()
    }

    pub fn set(&mut self, key: ConfigKey, value: Value) {
        let skills = self.skills_mut();
        let segments: Vec<&str> = key.name().split('.').collect();
        match segments.as_slice() {
            [name] => assign(skills, name, value),
            [parent, child] => {
                expand_to_table(skills, parent);
                if let Some(table) = skills.get_mut(parent).and_then(Item::as_table_like_mut) {
                    assign(table, child, value);
                }
            }
            _ => {}
        }
    }

    /// Whether anything was removed.
    pub fn unset(&mut self, key: ConfigKey) -> bool {
        let Some(skills) = self.document.get_mut(SKILLS_TABLE).and_then(Item::as_table_like_mut) else {
            return false;
        };
        let segments: Vec<&str> = key.name().split('.').collect();
        match segments.as_slice() {
            [name] => skills.remove(name).is_some(),
            [parent, child] => {
                let Some(item) = skills.get_mut(parent) else {
                    return false;
                };
                if item.is_value() && item.as_bool().is_some() {
                    if *child == "enabled" {
                        skills.remove(parent);
                        return true;
                    }
                    return false;
                }
                let Some(table) = item.as_table_like_mut() else {
                    return false;
                };
                let removed = table.remove(child).is_some();
                let emptied = removed && table.is_empty();
                if emptied {
                    skills.remove(parent);
                }
                removed
            }
            _ => false,
        }
    }

    pub fn has_skills(&self) -> bool {
        self.document.contains_key(SKILLS_TABLE)
    }

    /// Renders the document with its `[skills]` table replaced by `template`, leaving every other table alone.
    pub fn render_with_skills_from(&self, template: &str) -> String {
        let mut rest = self.document.clone();
        rest.remove(SKILLS_TABLE);
        let kept = rest.to_string();
        if kept.trim().is_empty() {
            return template.to_string();
        }
        format!("{}\n{template}", kept.trim_end())
    }

    fn skills_mut(&mut self) -> &mut dyn TableLike {
        let usable = self
            .document
            .get(SKILLS_TABLE)
            .is_some_and(|item| item.as_table_like().is_some());
        if !usable {
            self.document.insert(SKILLS_TABLE, Item::Table(Table::new()));
        }
        self.document
            .get_mut(SKILLS_TABLE)
            .and_then(Item::as_table_like_mut)
            .expect("the skills table was just ensured")
    }
}

fn assign(table: &mut dyn TableLike, name: &str, mut value: Value) {
    match table.get_mut(name) {
        Some(existing) => {
            if let Some(old) = existing.as_value() {
                *value.decor_mut() = old.decor().clone();
            }
            *existing = Item::Value(value);
        }
        None => {
            table.insert(name, Item::Value(value));
        }
    }
}

/// `audit = true` becomes `[skills.audit]` with `enabled = true`, so a sub-key
/// can be set beside the flag it replaces.
fn expand_to_table(skills: &mut dyn TableLike, name: &str) {
    let existing = skills.get(name);
    if existing.is_some_and(|item| item.as_table_like().is_some()) {
        return;
    }
    let mut table = Table::new();
    if let Some(enabled) = existing.and_then(Item::as_bool) {
        table.insert("enabled", Item::Value(enabled.into()));
    }
    skills.insert(name, Item::Table(table));
}
