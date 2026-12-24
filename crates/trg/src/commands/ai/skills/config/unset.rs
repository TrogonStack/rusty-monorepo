use clap::Args;
use serde_json::{Map, Value};

use super::common::CommonArgs;
use super::environment::Environment;
use super::report::{failure, out};
use crate::agentskills::settings::config_document::ConfigDocument;
use crate::agentskills::settings::error::SettingsError;
use crate::agentskills::settings::setting_input::resolve_key;
use crate::exit_code::ExitCode;
use crate::output::print_json;

#[derive(Args)]
pub struct UnsetArgs {
    /// The setting to remove, such as `mode` or `agents.default`
    pub key: String,

    #[command(flatten)]
    pub common: CommonArgs,
}

impl UnsetArgs {
    pub fn handle(&self, env: &Environment) -> ExitCode {
        let key = match resolve_key(&self.key) {
            Ok(key) => key,
            Err(error) => return failure(&error, error.fix()),
        };
        let file = env.file(self.common.write_scope());
        let result = (|| -> Result<_, SettingsError> {
            if !file.exists() {
                return Ok(false);
            }
            let _lock = file.lock()?;
            let Some(text) = file.read_text()? else {
                return Ok(false);
            };
            let mut document = ConfigDocument::parse(&text, file.path())?;
            let removed = document.unset(key);
            if removed {
                file.write(&document.render())?;
            }
            Ok(removed)
        })();
        let removed = match result {
            Ok(removed) => removed,
            Err(error) => return failure(&error, error.fix().map(str::to_string)),
        };

        if self.common.is_json() {
            let mut document = Map::new();
            document.insert("key".to_string(), Value::from(key.name()));
            document.insert("removed".to_string(), Value::from(removed));
            document.insert("path".to_string(), Value::from(file.path().display().to_string()));
            return print_json(&Value::Object(document), ExitCode::Success);
        }
        if removed {
            out(format!("Unset {key} ({})", file.path().display()));
        } else {
            out(format!("{key} is not set in {}", file.path().display()));
        }
        ExitCode::Success
    }
}
