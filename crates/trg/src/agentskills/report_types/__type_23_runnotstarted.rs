#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Why a run never reached the harness.
///
/// A run stopped for one of these reasons has no workspace and no transcript, so every
/// reader that must tell an executed run from an unexecuted one asks `RunRecord::started`
/// rather than testing a failure kind of its own. Adding a reason here therefore teaches
/// every such reader at once, which is what the cost ceiling and the unsupported control
/// each failed to do for the other.
#[derive(Debug, Clone, PartialEq)]
pub enum RunNotStarted {
    CostCeilingExhausted {
        spent_usd: f64,
        ceiling_usd: f64,
    },
    ControlUnsupported {
        control: HarnessControl,
        runner: Runner,
    },
    /// The runner drives a tool allowlist, but the effective grant narrowed to nothing
    /// the runner's own flag can express: an empty value is not how any harness denies
    /// every tool, and no runner's help text says what it does with one, so trg refuses
    /// to guess rather than invoke the harness on an unrepresentable grant.
    ToolGrantUnrepresentable {
        runner: Runner,
    },
    /// The runner drives this control by writing into its config home, and the run was
    /// told to use a config home it does not own. Injecting there would leave whatever the
    /// operator already configured in force alongside what the case declared, so the run
    /// would not be the run the report describes.
    ControlNeedsRunOwnedConfigHome {
        control: HarnessControl,
        runner: Runner,
        environment: EnvironmentPolicy,
    },
}

impl RunNotStarted {
    pub(super) fn kind(&self) -> NotStartedKind {
        match self {
            Self::CostCeilingExhausted { .. } => NotStartedKind::CostCeiling,
            Self::ControlUnsupported { .. }
            | Self::ToolGrantUnrepresentable { .. }
            | Self::ControlNeedsRunOwnedConfigHome { .. } => NotStartedKind::UnsupportedControl,
        }
    }

    pub(super) fn warning(&self) -> String {
        match self {
            Self::CostCeilingExhausted { spent_usd, ceiling_usd } => format!(
                "the pass has spent ${spent_usd:.2} against a ${ceiling_usd:.2} cost ceiling, so this run was not started"
            ),
            Self::ControlUnsupported { control, runner } => {
                format!("{}, so this run was not started", runner.unsupported_reason(*control))
            }
            Self::ToolGrantUnrepresentable { runner } => format!(
                "the {} harness has no way to express denying every tool, so this run was not started",
                runner.display_name()
            ),
            Self::ControlNeedsRunOwnedConfigHome {
                control,
                runner,
                environment,
            } => format!(
                "the {} harness offers no flag that excludes the operator's own {}, so trg only declares them in a config home the run owns, which `--environment isolated` creates and `--environment {}` does not, so this run was not started",
                runner.display_name(),
                control.label(),
                environment.as_str()
            ),
        }
    }
}
