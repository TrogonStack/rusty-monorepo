use clap::Args;
use serde_json::{Map, Value};

use super::common::CommonArgs;
use super::environment::Environment;
use super::report::{failure, out};
use crate::agentskills::settings::config_document::ConfigDocument;
use crate::agentskills::settings::config_scope::ConfigScope;
use crate::agentskills::settings::edit_error::EditError;
use crate::agentskills::settings::error::SettingsError;
use crate::agentskills::settings::setting_input::{parse_value, resolve_key};
use crate::exit_code::ExitCode;
use crate::output::print_json;

#[derive(Args)]
pub struct SetArgs {
    /// The setting to change, such as `mode` or `agents.default`
    pub key: String,

    /// The new value; lists take comma or space separated entries
    #[arg(num_args = 0..)]
    pub values: Vec<String>,

    #[command(flatten)]
    pub common: CommonArgs,
}

impl SetArgs {
    pub fn handle(&self, env: &Environment) -> ExitCode {
        let key = match resolve_key(&self.key) {
            Ok(key) => key,
            Err(error) => return failure(&error, error.fix()),
        };
        let scope = self.common.write_scope();
        if scope == ConfigScope::Local && key.is_global_only() {
            let error = EditError::GlobalOnly {
                key: key.name().to_string(),
            };
            return failure(&error, error.fix());
        }
        let value = match parse_value(key, &self.values) {
            Ok(value) => value,
            Err(error) => return failure(&error, error.fix()),
        };
        let shown = value.to_string().trim().to_string();

        let file = env.file(scope);
        let result = (|| -> Result<_, SettingsError> {
            let _lock = file.lock()?;
            let text = file.read_text()?.unwrap_or_default();
            let mut document = ConfigDocument::parse(&text, file.path())?;
            document.set(key, value);
            file.write(&document.render())
        })();
        if let Err(error) = result {
            return failure(&error, error.fix().map(str::to_string));
        }

        if self.common.is_json() {
            let mut document = Map::new();
            document.insert("key".to_string(), Value::from(key.name()));
            document.insert("value".to_string(), Value::from(shown));
            document.insert("path".to_string(), Value::from(file.path().display().to_string()));
            return print_json(&Value::Object(document), ExitCode::Success);
        }
        out(format!("Set {key} = {shown} ({})", file.path().display()));
        ExitCode::Success
    }
}
