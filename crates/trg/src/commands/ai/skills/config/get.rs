use clap::Args;
use serde_json::{Map, Value};

use super::common::CommonArgs;
use super::display::lines;
use super::environment::Environment;
use super::report::{failure, out, warnings};
use crate::agentskills::settings::key::ConfigKey;
use crate::agentskills::settings::loaded_settings::LoadedSettings;
use crate::agentskills::settings::selection::ConfigSelection;
use crate::agentskills::settings::setting_input::resolve_key;
use crate::exit_code::ExitCode;
use crate::output::print_json;

#[derive(Args)]
pub struct GetArgs {
    /// The setting to read, such as `mode` or `agents.default`
    pub key: String,

    #[command(flatten)]
    pub common: CommonArgs,
}

impl GetArgs {
    pub fn handle(&self, env: &Environment) -> ExitCode {
        let key = match resolve_key(&self.key) {
            Ok(key) => key,
            Err(error) => return failure(&error, error.fix()),
        };
        let found = match self.common.selected_scope() {
            None => effective(env, key),
            Some(scope) => in_file(env, key, scope),
        };
        let (value, source) = match found {
            Ok(found) => found,
            Err(code) => return code,
        };
        if self.common.is_json() {
            let mut document = Map::new();
            document.insert("key".to_string(), Value::from(key.name()));
            document.insert("value".to_string(), value.clone().unwrap_or(Value::Null));
            document.insert("source".to_string(), source.map_or(Value::Null, Value::from));
            let code = if value.is_some() {
                ExitCode::Success
            } else {
                ExitCode::Failed
            };
            return print_json(&Value::Object(document), code);
        }
        match value {
            Some(value) => {
                for line in lines(&value) {
                    out(line);
                }
                ExitCode::Success
            }
            None => ExitCode::Failed,
        }
    }
}

type Found = Result<(Option<Value>, Option<&'static str>), ExitCode>;

fn effective(env: &Environment, key: ConfigKey) -> Found {
    let loaded = LoadedSettings::load(ConfigSelection::default(), env.global, &env.root)
        .map_err(|error| failure(&error, error.fix().map(str::to_string)))?;
    warnings(&loaded.warnings);
    let setting = loaded.settings.effective(key);
    Ok((Some(setting.value), Some(setting.origin.name())))
}

fn in_file(env: &Environment, key: ConfigKey, scope: crate::agentskills::settings::config_scope::ConfigScope) -> Found {
    let table = env
        .file(scope)
        .read_skills_table()
        .map_err(|error| failure(&error, error.fix().map(str::to_string)))?;
    let raw = table.and_then(|table| serde_json::to_value(table).ok());
    let value = key
        .name()
        .split('.')
        .try_fold(raw.as_ref(), |current, segment| {
            current.and_then(|value| value.get(segment)).map(Some)
        })
        .flatten()
        .cloned();
    let source = value.as_ref().map(|_| scope.name());
    Ok((value, source))
}
