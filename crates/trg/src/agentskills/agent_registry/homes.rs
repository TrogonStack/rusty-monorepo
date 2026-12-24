use std::path::{Path, PathBuf};

use regex::{Captures, Regex};

use super::constants::OPENCLAW_STATE_DIRS;
use super::machine::Machine;
use super::node_path::{expand_home_prefix, join, resolve};

impl Machine<'_> {
    pub fn reasonix_home(&self) -> PathBuf {
        if let Some(value) = self.env().non_empty("REASONIX_HOME") {
            return PathBuf::from(value);
        }
        if self.platform().is_windows() {
            let roaming = match self.env().non_empty("APPDATA") {
                Some(value) => PathBuf::from(value),
                None => join(self.home(), "AppData/Roaming"),
            };
            return join(&roaming, "reasonix");
        }
        join(self.home(), ".reasonix")
    }

    pub fn qwen_home(&self) -> PathBuf {
        match self.env().var("QWEN_HOME").filter(|value| !value.is_empty()) {
            Some(value) => resolve(self.working_dir(), &expand_home_prefix(&value, self.home())),
            None => join(self.home(), ".qwen"),
        }
    }

    pub fn hermes_home(&self) -> PathBuf {
        if let Some(override_home) = self.env().non_empty("HERMES_HOME") {
            let mut expanded = self.expand_dollar_variables(&override_home);
            if self.platform().is_windows() {
                expanded = self.expand_percent_variables(&expanded);
            }
            return expand_home_prefix(&expanded, self.home());
        }
        let suffix = self.env().var("HERMES_DATA_DIR_SUFFIX").unwrap_or_default();
        if self.platform().is_windows() {
            let local = match self.env().non_empty("LOCALAPPDATA") {
                Some(value) => PathBuf::from(value),
                None => join(self.home(), "AppData/Local"),
            };
            return join(&local, &format!("hermes{suffix}"));
        }
        join(self.home(), &format!(".hermes{suffix}"))
    }

    fn expand_dollar_variables(&self, value: &str) -> String {
        let pattern = Regex::new(r"\$(?:\{([^}]+)\}|([A-Za-z0-9_]+))").expect("static pattern");
        pattern
            .replace_all(value, |caps: &Captures<'_>| {
                let name = caps.get(1).or_else(|| caps.get(2)).map_or("", |m| m.as_str());
                self.env().var(name).unwrap_or_else(|| caps[0].to_string())
            })
            .into_owned()
    }

    fn expand_percent_variables(&self, value: &str) -> String {
        let pattern = Regex::new(r"%([^%]+)%").expect("static pattern");
        pattern
            .replace_all(value, |caps: &Captures<'_>| {
                self.env().var(&caps[1]).unwrap_or_else(|| caps[0].to_string())
            })
            .into_owned()
    }

    pub fn openclaw_skills_dir(&self) -> PathBuf {
        let mut home = self.home().to_path_buf();
        let override_home = self
            .env()
            .non_empty("OPENCLAW_HOME")
            .filter(|value| value != "undefined" && value != "null");
        if let Some(override_home) = override_home {
            home = resolve(self.working_dir(), &expand_home_prefix(&override_home, &home));
        }
        if let Some(state) = self.env().non_empty("OPENCLAW_STATE_DIR") {
            let state = resolve(self.working_dir(), &expand_home_prefix(&state, &home));
            return join(&state, "skills");
        }
        OPENCLAW_STATE_DIRS
            .iter()
            .map(|dir| join(&home, dir))
            .find(|dir| self.exists(dir))
            .map_or_else(|| join(&home, ".openclaw/skills"), |dir| join(&dir, "skills"))
    }

    pub fn eve_project_present(&self, project_root: &Path) -> bool {
        self.exists(&join(project_root, "agent"))
            && self
                .fs()
                .read_to_string(&join(project_root, "package.json"))
                .ok()
                .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
                .is_some_and(|manifest| {
                    ["dependencies", "devDependencies"]
                        .iter()
                        .any(|section| is_truthy(manifest.get(section).and_then(|d| d.get("eve"))))
                })
    }
}

fn is_truthy(value: Option<&serde_json::Value>) -> bool {
    match value {
        None | Some(serde_json::Value::Null) => false,
        Some(serde_json::Value::Bool(flag)) => *flag,
        Some(serde_json::Value::String(text)) => !text.is_empty(),
        Some(serde_json::Value::Number(number)) => number.as_f64().is_some_and(|n| n != 0.0),
        Some(_) => true,
    }
}

#[cfg(test)]
#[path = "homes_tests.rs"]
mod tests;
