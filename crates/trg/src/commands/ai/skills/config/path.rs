use serde_json::{Map, Value};

use super::common::CommonArgs;
use super::environment::Environment;
use super::report::out;
use crate::agentskills::settings::config_file::ConfigFile;
use crate::agentskills::settings::config_scope::ConfigScope;
use crate::exit_code::ExitCode;
use crate::output::print_json;

fn entry(file: &ConfigFile) -> Value {
    let mut map = Map::new();
    map.insert("path".to_string(), Value::from(file.path().display().to_string()));
    map.insert("exists".to_string(), Value::from(file.exists()));
    Value::Object(map)
}

fn status(file: &ConfigFile) -> &'static str {
    if file.exists() {
        "(exists)"
    } else {
        "(not created)"
    }
}

pub fn handle(args: &CommonArgs, env: &Environment) -> ExitCode {
    match args.selected_scope() {
        Some(scope) => {
            let file = env.file(scope);
            if args.is_json() {
                return print_json(&entry(&file), ExitCode::Success);
            }
            out(file.path().display());
        }
        None => {
            let local = env.file(ConfigScope::Local);
            let global = env.file(ConfigScope::Global);
            if args.is_json() {
                let mut map = Map::new();
                map.insert("local".to_string(), entry(&local));
                map.insert("global".to_string(), entry(&global));
                return print_json(&Value::Object(map), ExitCode::Success);
            }
            out(format!("local:  {} {}", local.path().display(), status(&local)));
            out(format!("global: {} {}", global.path().display(), status(&global)));
        }
    }
    ExitCode::Success
}
