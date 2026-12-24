//! `trg exec run` — exec-replace into any command with its `env` resolved
//! the same way `trg mcp proxy` resolves a server's vars — and
//! `trg exec list`, which names the entries `run` will accept.
//!
//! `run`'s target is named with `--name` (`trg exec run --name <name>`)
//! rather than read as a bare word, so an entry drawn from the namespace an
//! operator controls (`[exec.<name>]`) can never be mistaken for a
//! subcommand: a config that declares `[exec.list]` stays reachable.
//!
//! `run` never supervises what it launches. `exec(2)` replaces the current
//! process image in place, so the launched command inherits this process's
//! pid, becomes the session's foreground job, and answers signals directly —
//! there is no `trg` left afterward to get in the way of, or to forward a
//! signal through.

use std::collections::HashMap;
use std::os::unix::process::CommandExt;
use std::path::Path;

use clap::{Args, Subcommand};
use serde::Serialize;

use crate::config::{self, LoadedExec};
use crate::exit_code::ExitCode;
use crate::output::{print_json, OutputFormat};
use crate::telemetry::semconv::trg::EXEC_ENV_VAR_COUNT;
use crate::telemetry::{propagation, Telemetry};

#[derive(Subcommand)]
pub enum ExecCommands {
    /// Exec-replace into a configured `[exec.<name>]` entry
    Run(ExecArgs),
    /// List the `[exec.<name>]` entries `run` will accept
    List(ExecListArgs),
}

#[path = "exec_types/__type_1_execargs.rs"]
mod __type_1_execargs;
pub use self::__type_1_execargs::ExecArgs;

fn parse_env_pair(raw: &str) -> Result<(String, String), String> {
    let (key, value) = raw
        .split_once('=')
        .ok_or_else(|| format!("`{raw}` is not `KEY=VALUE`"))?;
    if key.is_empty() {
        return Err(format!("`{raw}` has an empty key"));
    }
    Ok((key.to_string(), value.to_string()))
}

#[path = "exec_types/__type_2_execlistargs.rs"]
mod __type_2_execlistargs;
pub use self::__type_2_execlistargs::ExecListArgs;

/// `trg exec list` — a plain config read, no secrets backend involved: the
/// names are declared in the clear, only the values behind an entry's `env`
/// are ever resolved through one.
pub fn list(config_path: &Path, args: &ExecListArgs) -> ExitCode {
    match config::list_exec_names(config_path) {
        Ok(names) => report_names(&names, args.output_format),
        Err(e) => report_failure(&e.to_string(), args.output_format),
    }
}

#[cfg_attr(
    dylint_lib = "trogon_dylint_lints",
    expect(
        debug_remnants,
        reason = "This function renders the CLI response or an operator action on its designated stream; tracing must not replace that output"
    )
)]
fn report_names(names: &[String], format: OutputFormat) -> ExitCode {
    if format.is_json() {
        #[derive(Serialize)]
        struct ExecListDocument<'a> {
            entries: &'a [String],
        }
        let document = ExecListDocument { entries: names };
        return print_json(&document, ExitCode::Success);
    }

    if names.is_empty() {
        eprintln!("no [exec] entries configured");
        return ExitCode::Success;
    }
    for name in names {
        println!("{name}");
    }
    ExitCode::Success
}

/// Resolves everything the launched command needs, including the trace
/// context it continues, which is why this runs inside the root span. The
/// `exec(2)` itself is left to [`PreparedLaunch::exec`], outside it.
pub fn run(loaded: LoadedExec, args: &ExecArgs) -> PreparedLaunch {
    // The entry's own `unset` and a caller's `--unset` answer the same
    // question — which inherited vars must not reach the child — so both are
    // applied before anything is layered back on, in the order they arrived.
    let unset: Vec<String> = loaded.unset.iter().cloned().chain(args.unset.iter().cloned()).collect();

    let parent: HashMap<String, String> = std::env::vars().collect();
    let env = traced_merge_env(&parent, &unset, &loaded.env, &args.env);

    let mut command_args = loaded.args;
    command_args.extend(args.extra_args.iter().cloned());

    PreparedLaunch::new(loaded.command, command_args, env, args.output_format)
}

/// [`merge_env`] under a span recording how many variables the launched
/// command receives, and never which ones or what they hold: the entry's own
/// `env` is where its resolved secrets live.
fn traced_merge_env(
    parent: &HashMap<String, String>,
    unset: &[String],
    entry_env: &HashMap<String, String>,
    cli_env: &[(String, String)],
) -> HashMap<String, String> {
    let span = tracing::info_span!("merge env", { EXEC_ENV_VAR_COUNT } = tracing::field::Empty);
    span.in_scope(|| {
        let env = merge_env(parent, unset, entry_env, cli_env);
        span.record(EXEC_ENV_VAR_COUNT, i64::try_from(env.len()).unwrap_or(i64::MAX));
        env
    })
}

/// The environment the launched command actually sees: everything this
/// process has, minus what was told to leave, with the entry's own values
/// layered on and a caller's `--env` layered last so a one-off change always
/// wins over what the entry declared.
fn merge_env(
    parent: &HashMap<String, String>,
    unset: &[String],
    entry_env: &HashMap<String, String>,
    cli_env: &[(String, String)],
) -> HashMap<String, String> {
    let mut out = parent.clone();

    for key in unset {
        out.remove(key);
    }
    for (key, value) in entry_env {
        out.insert(key.clone(), value.clone());
    }
    for (key, value) in cli_env {
        out.insert(key.clone(), value.clone());
    }

    out
}

#[path = "exec_types/__type_3_preparedlaunch.rs"]
mod __type_3_preparedlaunch;
pub use self::__type_3_preparedlaunch::PreparedLaunch;

#[cfg_attr(
    dylint_lib = "trogon_dylint_lints",
    expect(
        debug_remnants,
        reason = "This function renders the CLI response or an operator action on its designated stream; tracing must not replace that output"
    )
)]
fn report_failure(message: &str, format: OutputFormat) -> ExitCode {
    if format.is_json() {
        #[derive(Serialize)]
        struct ExecFailureDocument<'a> {
            error: &'a str,
        }
        let document = ExecFailureDocument { error: message };
        return print_json(&document, ExitCode::Failed);
    }
    eprintln!("{message}");
    ExitCode::Failed
}

#[cfg(test)]
#[path = "exec_tests.rs"]
mod tests;
