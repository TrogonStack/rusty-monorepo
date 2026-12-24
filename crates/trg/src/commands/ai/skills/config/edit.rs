use std::process::Command;

use super::common::CommonArgs;
use super::environment::Environment;
use super::init::create;
use super::report::{failure, out};
use super::validate;
use crate::exit_code::ExitCode;

fn editor_command() -> Vec<String> {
    let chosen = ["VISUAL", "EDITOR"]
        .iter()
        .filter_map(|name| std::env::var(name).ok())
        .find(|value| !value.trim().is_empty())
        .unwrap_or_else(|| "vi".to_string());
    chosen.split_whitespace().map(str::to_string).collect()
}

pub fn handle(args: &CommonArgs, env: &Environment) -> ExitCode {
    let scope = args.write_scope();
    let file = env.file(scope);
    if !file.exists() {
        if let Err(error) = create(&file, scope, false) {
            return failure(&error, error.fix().map(str::to_string));
        }
        out(format!("Created {scope} config at {}", file.path().display()));
    }
    let mut words = editor_command();
    let program = words.remove(0);
    match Command::new(&program).args(&words).arg(file.path()).status() {
        Ok(status) if status.success() => {}
        Ok(_) => return ExitCode::Failed,
        Err(error) => return failure(format!("could not run {program}: {error}"), None),
    }
    let scoped = CommonArgs {
        local: scope == crate::agentskills::settings::config_scope::ConfigScope::Local,
        global: scope == crate::agentskills::settings::config_scope::ConfigScope::Global,
        output_format: args.output_format,
    };
    validate::handle(&scoped, env)
}
