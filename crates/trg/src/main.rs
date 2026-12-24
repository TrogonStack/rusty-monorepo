use std::path::Path;

use tracing::Instrument;

use trg::cli::Cli;
use trg::commands::ai::AiCommands;
use trg::commands::exec::{ExecCommands, PreparedLaunch};
use trg::commands::mcp::{report_startup_failure, McpCommands};
use trg::commands::Commands;
use trg::config;
use trg::exit_code::ExitCode;
use trg::secrets::{vars, Registry};
use trg::wiring::{wire_mcp, WireError};

/// `trg doctor` reads the config for the backends alone, since a config that
/// declares one before declaring anything that uses it is still a config this
/// command can answer about.
fn wire_secrets(config_path: &Path) -> Result<Registry, Box<WireError>> {
    let section = config::load_secrets(config_path).map_err(WireError::from)?;
    Ok(Registry::new(section))
}

/// Resolve one `[exec.<name>]` entry, the same two-step shape as `wire_mcp`:
/// the config is parsed and the entry located before a secrets backend needs
/// to be reachable.
async fn wire_exec(config_path: &Path, name: &str) -> Result<config::LoadedExec, Box<WireError>> {
    let pending = config::load_exec(config_path, name).map_err(WireError::from)?;
    let registry = Registry::new(pending.secrets.clone());
    let fetched = vars::fetch(&registry, &pending.secret_vars())
        .await
        .map_err(WireError::from)?;
    pending.finish(&fetched).map_err(|e| Box::new(WireError::from(e)))
}

/// How a subcommand hands control back to `main`: most exit with a code, but
/// `trg exec run` replaces the process, which can only happen once the root
/// span has ended and been exported.
enum Outcome {
    Exit(ExitCode),
    Exec(PreparedLaunch),
}

/// A proxy forwards one stdio session for as long as its host keeps it open,
/// so a worker per core would sit idle for the life of every MCP server an
/// editor starts.
fn runtime_for(command: &Commands) -> tokio::runtime::Builder {
    match command {
        Commands::Mcp {
            command: McpCommands::Proxy(_),
        } => tokio::runtime::Builder::new_current_thread(),
        _ => tokio::runtime::Builder::new_multi_thread(),
    }
}

/// Git runs `gpg.ssh.program` as `ssh-keygen -Y ...` and reads its exit
/// status as `ssh-keygen`'s, so this answers with `ssh-keygen`'s statuses
/// rather than `trg`'s, and replaces itself with the real `ssh-keygen` for
/// every mode but signing before any runtime or telemetry starts.
fn signing_program(
    config_path: &Path,
    args: &[std::ffi::OsString],
    command_identity: trg::telemetry::CommandIdentity,
) -> std::process::ExitCode {
    match trg::git::ssh::read(args) {
        trg::git::ssh::Invocation::Passthrough(args) => {
            std::process::ExitCode::from(trg::git::ssh::pass_through(&args))
        }
        trg::git::ssh::Invocation::Sign(request) => {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("a tokio runtime");
            let status = runtime.block_on(async {
                let telemetry = trg::telemetry::init(command_identity);
                let status = trg::git::ssh::run(config_path, request)
                    .instrument(telemetry.root_span())
                    .await;
                telemetry.shutdown(ExitCode::from_success(status == 0));
                status
            });
            runtime.shutdown_background();
            std::process::ExitCode::from(status)
        }
    }
}

fn main() -> std::process::ExitCode {
    let (cli, command_identity) = Cli::parse_with_command_identity();
    if let Some(args) = cli.ssh_signing_args() {
        return signing_program(&cli.config_path(), args, command_identity);
    }
    let runtime = runtime_for(&cli.command).enable_all().build().expect("a tokio runtime");
    let code = runtime.block_on(run(cli, command_identity));
    // A blocking task still parked on I/O, such as an OAuth callback listener,
    // would keep a plain drop of the runtime waiting forever.
    runtime.shutdown_background();
    code.into()
}

#[cfg_attr(
    dylint_lib = "trogon_dylint_lints",
    expect(
        debug_remnants,
        reason = "This function renders the CLI response or an operator action on its designated stream; tracing must not replace that output"
    )
)]
async fn run(cli: Cli, command_identity: trg::telemetry::CommandIdentity) -> ExitCode {
    let config_path = &cli.config_path();
    let global_config = cli.global_config_location();
    let telemetry = trg::telemetry::init(command_identity);
    let root_span = telemetry.root_span();

    let fs = trg::fs::RealFS;

    let outcome = async {
        match cli.command {
            Commands::Ai { command } => match command {
                AiCommands::Skills { command } => Outcome::Exit(command.handle(&fs, &global_config)),
            },
            Commands::Mcp { command } => Outcome::Exit(match command.server_name().map(str::to_owned) {
                Some(server_name) => match wire_mcp(config_path, &server_name, command.needs_endpoint()).await {
                    Ok(ctx) => command.handle(&ctx).await,
                    Err(e) => report_startup_failure(&command, &e).await,
                },
                None => match command {
                    McpCommands::List(args) => trg::commands::mcp::list(config_path, &args).await,
                    McpCommands::Search(args) => args.run(config_path).await,
                    McpCommands::Serve(args) => args.run(config_path).await,
                    _ => unreachable!("only list, search and serve operate on all servers"),
                },
            }),
            Commands::Secret { command } => Outcome::Exit(match wire_secrets(config_path) {
                Ok(registry) => command.handle(&registry).await,
                Err(e) => {
                    eprintln!("{e}");
                    ExitCode::Failed
                }
            }),
            Commands::Doctor(args) => Outcome::Exit(match wire_secrets(config_path) {
                Ok(registry) => trg::commands::doctor::run(&registry, &args).await,
                Err(e) => {
                    eprintln!("{e}");
                    ExitCode::Failed
                }
            }),
            Commands::Git { .. } => unreachable!("git signing is answered in `main` with ssh-keygen's exit statuses"),
            Commands::Exec { command } => match command {
                ExecCommands::Run(args) => match wire_exec(config_path, &args.name).await {
                    Ok(loaded) => Outcome::Exec(trg::commands::exec::run(loaded, &args)),
                    Err(e) => {
                        eprintln!("{e}");
                        Outcome::Exit(ExitCode::Failed)
                    }
                },
                ExecCommands::List(args) => Outcome::Exit(trg::commands::exec::list(config_path, &args)),
            },
        }
    }
    .instrument(root_span)
    .await;

    trg::agentskills::runner::group::yield_to_termination();
    match outcome {
        Outcome::Exit(code) => {
            telemetry.shutdown(code);
            code
        }
        Outcome::Exec(launch) => launch.exec(telemetry),
    }
}
