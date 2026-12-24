#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Args)]
pub struct ExecArgs {
    /// The `[exec.<name>]` entry to launch
    #[arg(long)]
    pub name: String,

    /// A one-off KEY=VALUE override, applied after the entry's own `env`.
    ///
    /// For a literal like `DEBUG=1`, never a secret: this lands in argv and
    /// shell history like any other flag. A secret belongs in the entry's
    /// `env` table, named the way its backend addresses secrets and resolved
    /// the same way `trg secret get` reads one.
    #[arg(long = "env", value_name = "KEY=VALUE", value_parser = parse_env_pair)]
    pub env: Vec<(String, String)>,

    /// Remove an inherited variable before the entry's own `env` is applied
    #[arg(long = "unset", value_name = "KEY")]
    pub unset: Vec<String>,

    /// Output format. Only ever rendered on failure to start the command:
    /// success replaces this process, so there is nothing left to render.
    #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
    pub output_format: OutputFormat,

    /// Everything after `--` is appended after the entry's own `args` and
    /// handed to the launched command untouched. The `--` is what lets clap
    /// tell a typo in one of `trg exec`'s own flags (`--evn` for `--env`)
    /// apart from a flag meant for the launched command: without it, both
    /// look like the same kind of unrecognized token, and a typo would
    /// silently become a literal argument to the child instead of failing.
    #[arg(last = true)]
    pub extra_args: Vec<String>,
}
