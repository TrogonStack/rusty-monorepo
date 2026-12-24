use serde_json::{Map, Value};

use super::common::CommonArgs;
use super::display::{flatten, inline};
use super::environment::Environment;
use super::report::{failure, out, warnings};
use crate::agentskills::settings::config_scope::ConfigScope;
use crate::agentskills::settings::key::ConfigKey;
use crate::agentskills::settings::loaded_settings::LoadedSettings;
use crate::agentskills::settings::selection::ConfigSelection;
use crate::exit_code::ExitCode;
use crate::output::print_json;

pub fn handle(args: &CommonArgs, env: &Environment) -> ExitCode {
    match args.selected_scope() {
        Some(scope) => one_file(args, env, scope),
        None => effective(args, env),
    }
}

fn path_value(path: Option<&std::path::Path>) -> Value {
    path.map_or(Value::Null, |path| Value::from(path.display().to_string()))
}

fn effective(args: &CommonArgs, env: &Environment) -> ExitCode {
    let loaded = match LoadedSettings::load(ConfigSelection::default(), env.global, &env.root) {
        Ok(loaded) => loaded,
        Err(error) => return failure(&error, error.fix().map(str::to_string)),
    };

    if args.is_json() {
        let mut sources = Map::new();
        sources.insert("local".to_string(), path_value(loaded.local_source.as_deref()));
        sources.insert("global".to_string(), path_value(loaded.global_source.as_deref()));
        let mut config = Map::new();
        let mut effective = Map::new();
        for key in ConfigKey::displayed() {
            let setting = loaded.settings.effective(key);
            config.insert(key.name().to_string(), setting.value.clone());
            let mut entry = Map::new();
            entry.insert("value".to_string(), setting.value);
            entry.insert("source".to_string(), Value::from(setting.origin.name()));
            effective.insert(key.name().to_string(), Value::Object(entry));
        }
        let mut document = Map::new();
        document.insert("sources".to_string(), Value::Object(sources));
        document.insert("config".to_string(), Value::Object(config));
        document.insert("effective".to_string(), Value::Object(effective));
        return print_json(&Value::Object(document), ExitCode::Success);
    }

    warnings(&loaded.warnings);
    out("Effective config");
    match (&loaded.local_source, &loaded.global_source) {
        (None, None) => out("  (defaults)"),
        (local, global) => {
            if let Some(path) = local {
                out(format!("  local:  {}", path.display()));
            }
            if let Some(path) = global {
                out(format!("  global: {}", path.display()));
            }
        }
    }
    out("");
    let width = ConfigKey::displayed().map(|key| key.name().len()).max().unwrap_or(0);
    for key in ConfigKey::displayed() {
        let setting = loaded.settings.effective(key);
        out(format!(
            "  {:<width$}  {}  ({})",
            key.name(),
            inline(&setting.value),
            setting.origin
        ));
    }
    ExitCode::Success
}

fn one_file(args: &CommonArgs, env: &Environment, scope: ConfigScope) -> ExitCode {
    let file = env.file(scope);
    let table = match file.read_skills_table() {
        Ok(table) => table,
        Err(error) => return failure(&error, error.fix().map(str::to_string)),
    };
    let config = table
        .as_ref()
        .and_then(|table| serde_json::to_value(table).ok())
        .unwrap_or_else(|| Value::Object(Map::new()));

    if args.is_json() {
        let mut document = Map::new();
        document.insert("scope".to_string(), Value::from(scope.name()));
        document.insert("path".to_string(), Value::from(file.path().display().to_string()));
        document.insert("exists".to_string(), Value::from(table.is_some()));
        document.insert("config".to_string(), config);
        return print_json(&Value::Object(document), ExitCode::Success);
    }

    if table.is_none() {
        out(format!("No {scope} config file found at {}", file.path().display()));
        return ExitCode::Success;
    }
    out(format!("{scope} config ({})", file.path().display()));
    let mut entries = Vec::new();
    flatten("", &config, &mut entries);
    if entries.is_empty() {
        out("  (empty)");
    }
    for (name, value) in entries {
        out(format!("  {name} = {}", inline(&value)));
    }
    ExitCode::Success
}
