use clap::Args;
use serde_json::{Map, Value};

use super::common::CommonArgs;
use super::environment::Environment;
use super::report::{failure, out};
use crate::agentskills::settings::config_document::ConfigDocument;
use crate::agentskills::settings::config_file::ConfigFile;
use crate::agentskills::settings::config_scope::ConfigScope;
use crate::agentskills::settings::error::SettingsError;
use crate::agentskills::settings::template::starter;
use crate::exit_code::ExitCode;
use crate::output::print_json;

#[derive(Args)]
pub struct InitArgs {
    /// Replace the skills settings the file already has
    #[arg(long)]
    pub force: bool,

    #[command(flatten)]
    pub common: CommonArgs,
}

/// Writes the starter settings into `file`. Other tables the file carries, such
/// as `[mcp]` in the global config, are left as they are.
pub fn create(file: &ConfigFile, scope: ConfigScope, force: bool) -> Result<(), SettingsError> {
    file.locked(|| {
        let template = starter(scope);
        let existing = file.read_text()?;
        let Some(text) = existing.filter(|text| !text.trim().is_empty()) else {
            return file.write(template);
        };
        let document = ConfigDocument::parse(&text, file.path())?;
        if document.has_skills() && !force {
            return Err(SettingsError::FileExists(file.path().to_path_buf()));
        }
        file.write(&document.render_with_skills_from(template))
    })
}

impl InitArgs {
    pub fn handle(&self, env: &Environment) -> ExitCode {
        let scope = self.common.write_scope();
        let file = env.file(scope);
        if let Err(error) = create(&file, scope, self.force) {
            return failure(&error, error.fix().map(str::to_string));
        }
        if self.common.is_json() {
            let mut map = Map::new();
            map.insert("scope".to_string(), Value::from(scope.name()));
            map.insert("path".to_string(), Value::from(file.path().display().to_string()));
            map.insert("created".to_string(), Value::from(true));
            return print_json(&Value::Object(map), ExitCode::Success);
        }
        out(format!("Created {scope} config at {}", file.path().display()));
        ExitCode::Success
    }
}
