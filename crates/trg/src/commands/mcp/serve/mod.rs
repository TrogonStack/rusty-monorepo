//! `trg mcp serve`: one local HTTP gateway in place of a `trg mcp proxy`
//! process per server per host session.
//!
//! A host owns the lifetime of the proxies it starts, so a host that keeps
//! many threads loaded keeps many idle proxies. The gateway is a single
//! process that outlives them: a host reaches `http://127.0.0.1:<port>/mcp/<server>`
//! (with a bearer token when one is configured), and the request is relayed to that server's configured
//! URL with its headers and OAuth token attached.

mod cli;
mod command;
mod constants;
mod failure;
mod format;
mod gateway;
mod guard;
mod launchd;
mod login;
mod readiness;
mod reply;
mod run;
mod status;
mod telemetry;
mod upstream;
mod upstreams;

use std::path::Path;

pub use cli::ServeArgs;
pub use command::ServeCommand;

use crate::config;
use crate::exit_code::ExitCode;

impl ServeArgs {
    #[cfg_attr(
        dylint_lib = "trogon_dylint_lints",
        expect(
            debug_remnants,
            reason = "serve renders its outcome or an operator action on its designated stream; tracing must not replace that output"
        )
    )]
    pub async fn run(self, config_path: &Path) -> ExitCode {
        match self.command {
            None => match run::run(config_path, self.listen).await {
                Ok(()) => ExitCode::Success,
                Err(error) => {
                    eprintln!("{error}");
                    ExitCode::Failed
                }
            },
            Some(ServeCommand::Install(output)) => finish(
                launchd::install(config_path, self.listen),
                "installed",
                output.output_format,
            ),
            Some(ServeCommand::Uninstall(output)) => finish(launchd::uninstall(), "removed", output.output_format),
            Some(ServeCommand::Status(output)) => {
                let listen = config::load_serve(config_path).and_then(|pending| pending.listen(self.listen));
                match listen {
                    Ok(listen) => status::status(listen, output.output_format).await,
                    Err(error) => {
                        eprintln!("{error}");
                        ExitCode::Failed
                    }
                }
            }
        }
    }
}

#[derive(serde::Serialize)]
struct Installed<'a> {
    action: &'a str,
    path: String,
}

#[cfg_attr(
    dylint_lib = "trogon_dylint_lints",
    expect(
        debug_remnants,
        reason = "this renders the outcome of an operator action on its designated stream; tracing must not replace that output"
    )
)]
fn finish(
    result: Result<std::path::PathBuf, launchd::LaunchdError>,
    verb: &str,
    format: crate::output::OutputFormat,
) -> ExitCode {
    match result {
        Ok(path) if format.is_json() => crate::output::print_json(
            &Installed {
                action: verb,
                path: path.display().to_string(),
            },
            ExitCode::Success,
        ),
        Ok(path) => {
            println!("{verb} {}", path.display());
            ExitCode::Success
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::Failed
        }
    }
}
