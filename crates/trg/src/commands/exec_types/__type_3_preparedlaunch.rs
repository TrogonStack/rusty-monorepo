#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// A command ready to replace this process, built while the root span was
/// current so its environment carries that span as the parent.
///
/// The replacement happens outside the root span on purpose: the span only
/// exports once it ends, and nothing runs in this process after a
/// successful `exec(2)` to end it.
pub struct PreparedLaunch {
    pub(super) command: String,
    pub(super) args: Vec<String>,
    pub(super) env: HashMap<String, String>,
    pub(super) output_format: OutputFormat,
}

impl PreparedLaunch {
    /// The trace context is injected into `env` directly rather than
    /// through `propagation::inject_std_command`, since the launched
    /// `Command` clears its environment and the carrier pairs must survive
    /// that.
    pub(super) fn new(
        command: String,
        args: Vec<String>,
        mut env: HashMap<String, String>,
        output_format: OutputFormat,
    ) -> Self {
        env.extend(propagation::carrier_pairs());
        Self {
            command,
            args,
            env,
            output_format,
        }
    }

    /// Ends `telemetry`, then replaces this process with the command, never
    /// returning on success. On failure, reports why and returns the exit
    /// code to leave with.
    pub fn exec(self, telemetry: Telemetry) -> ExitCode {
        self.exec_with(telemetry, |command| command.exec())
    }

    /// `env_clear` before `envs` is not optional: `merge_env`'s output
    /// already includes everything this process inherited that was worth
    /// keeping, so starting `Command` from its own default
    /// inherit-everything and layering `env` on top would mean an `unset`
    /// var reappeared underneath it instead of staying gone.
    pub(super) fn exec_with(
        self,
        telemetry: Telemetry,
        replace: impl FnOnce(&mut std::process::Command) -> std::io::Error,
    ) -> ExitCode {
        telemetry.end_before_exec();
        let message = self.replace_with(replace);
        report_failure(&message, self.output_format)
    }

    /// Returns only when `replace` failed, with a message naming the command
    /// and never its environment, which holds the entry's resolved secrets.
    pub(super) fn replace_with(&self, replace: impl FnOnce(&mut std::process::Command) -> std::io::Error) -> String {
        let mut command = std::process::Command::new(&self.command);
        command.args(&self.args).env_clear().envs(&self.env);
        let err = replace(&mut command);
        format!("could not start `{}`: {err}", self.command)
    }
}
