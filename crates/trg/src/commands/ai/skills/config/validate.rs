use serde_json::{Map, Value};

use super::common::CommonArgs;
use super::environment::Environment;
use super::report::{err, out};
use crate::agentskills::settings::config_file::ConfigFile;
use crate::agentskills::settings::config_scope::ConfigScope;
use crate::exit_code::ExitCode;
use crate::output::print_json;

struct Issue {
    scope: ConfigScope,
    path: String,
    code: &'static str,
    message: String,
}

pub fn handle(args: &CommonArgs, env: &Environment) -> ExitCode {
    let scopes: Vec<ConfigScope> = match args.selected_scope() {
        Some(scope) => vec![scope],
        None => vec![ConfigScope::Local, ConfigScope::Global],
    };
    let global_file = env.file(ConfigScope::Global);
    let mut checked: Vec<String> = Vec::new();
    let mut issues: Vec<Issue> = Vec::new();
    for scope in scopes {
        let file = env.file(scope);
        if scope == ConfigScope::Local && args.selected_scope().is_none() && file.is_same_file_as(&global_file) {
            continue;
        }
        check(&file, &mut checked, &mut issues);
    }

    let code = if issues.is_empty() {
        ExitCode::Success
    } else {
        ExitCode::Failed
    };
    if args.is_json() {
        return print_json(&document(&checked, &issues), code);
    }
    for issue in &issues {
        err(format!("{}: {}", issue.code, issue.message));
    }
    if issues.is_empty() {
        if checked.is_empty() {
            out("No config files found to validate.");
        } else {
            out(format!("Valid ({})", checked.join(", ")));
        }
    }
    code
}

fn check(file: &ConfigFile, checked: &mut Vec<String>, issues: &mut Vec<Issue>) {
    let path = file.path().display().to_string();
    match file.read_layer() {
        Ok(None) => {}
        Ok(Some((_, warnings))) => {
            checked.push(path.clone());
            for warning in warnings {
                issues.push(Issue {
                    scope: file.scope(),
                    path: path.clone(),
                    code: warning.code(),
                    message: warning.message(),
                });
            }
        }
        Err(error) => {
            checked.push(path.clone());
            issues.push(Issue {
                scope: file.scope(),
                path,
                code: "SKILLS_CONFIG_PARSE_ERROR",
                message: error.to_string(),
            });
        }
    }
}

fn document(checked: &[String], issues: &[Issue]) -> Value {
    let listed = issues
        .iter()
        .map(|issue| {
            let mut map = Map::new();
            map.insert("scope".to_string(), Value::from(issue.scope.name()));
            map.insert("path".to_string(), Value::from(issue.path.as_str()));
            map.insert("code".to_string(), Value::from(issue.code));
            map.insert("message".to_string(), Value::from(issue.message.as_str()));
            Value::Object(map)
        })
        .collect();
    let mut map = Map::new();
    map.insert("valid".to_string(), Value::from(issues.is_empty()));
    map.insert(
        "checked".to_string(),
        Value::Array(checked.iter().map(|path| Value::from(path.as_str())).collect()),
    );
    map.insert("issues".to_string(), Value::Array(listed));
    Value::Object(map)
}
