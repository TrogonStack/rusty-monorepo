#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Whether a harness offers a control is a fact about its own CLI; whether trg drives that
/// control is a fact about trg's invocation code. A single `Flag`-like value used to answer
/// both questions at once, which let a cell claim a mechanism no runner ever read. Keeping
/// `Driven` apart from `Offered` means only a cell trg actually exercises can hand out a
/// mechanism string, so an argument builder can never be built from a cell trg does not
/// drive.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum ControlSupport {
    /// The harness does not offer this control.
    Absent,
    /// The harness offers it; trg does not exercise it.
    Offered(ControlMechanism),
    /// The harness offers it and trg builds its invocation from this cell.
    Driven(ControlMechanism),
}

impl ControlSupport {
    pub fn is_offered(self) -> bool {
        !matches!(self, Self::Absent)
    }

    pub fn flag(self) -> Option<&'static str> {
        match self {
            Self::Driven(ControlMechanism::Flag(flag)) => Some(flag),
            Self::Driven(ControlMechanism::GuardedFlag { value, .. }) => Some(value),
            _ => None,
        }
    }

    /// The flag that must accompany `flag()` for a `GuardedFlag` cell to mean what it says.
    pub fn guard_flag(self) -> Option<&'static str> {
        match self {
            Self::Driven(ControlMechanism::GuardedFlag { guard, .. }) => Some(guard),
            _ => None,
        }
    }

    /// The file in the harness's config home a `ConfigFile` cell is delivered through, so
    /// a runner writes the name this table declares rather than one of its own.
    pub fn config_file_name(self) -> Option<&'static str> {
        match self {
            Self::Driven(ControlMechanism::ConfigFile { file, .. }) => Some(file),
            _ => None,
        }
    }

    /// Whether this control is only honest once the run owns the harness's config home.
    ///
    /// A config file carries no exclusivity: the operator's own entries in that home stay
    /// in force alongside the ones trg wrote, so a run under a config home trg does not
    /// own is not the run the report would describe.
    pub fn needs_run_owned_config_home(self) -> bool {
        matches!(self, Self::Driven(ControlMechanism::ConfigFile { .. }))
    }

    pub fn describe(self) -> String {
        match self {
            Self::Absent => "no".to_string(),
            Self::Offered(mechanism) => format!("{} (harness only)", mechanism.describe()),
            Self::Driven(mechanism) => mechanism.describe(),
        }
    }
}
