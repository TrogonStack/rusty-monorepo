//! What a command concluded, in the vocabulary the process exits with.
//!
//! A job that goes red has to say which kind of red it is. A skill that scored badly is a
//! finding worth reading; a runner that was never installed is a broken job that measured
//! nothing at all. Collapsed onto one code the two are indistinguishable, and they ask
//! opposite things of whoever the alert reaches: read the diff, or repair the machine.

use serde::{Serialize, Serializer};

/// The signals a pass is taken down on.
///
/// The same three the harness termination handler installs for, because a pass cut short
/// is exactly a pass one of those reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerminationSignal {
    Interrupt,
    Terminate,
    Hangup,
}

impl TerminationSignal {
    pub const ALL: [Self; 3] = [Self::Interrupt, Self::Terminate, Self::Hangup];

    pub fn number(self) -> i32 {
        match self {
            Self::Interrupt => libc::SIGINT,
            Self::Terminate => libc::SIGTERM,
            Self::Hangup => libc::SIGHUP,
        }
    }
}

#[path = "exit_code_types/__type_1_exitcode.rs"]
mod __type_1_exitcode;
pub use self::__type_1_exitcode::ExitCode;

#[cfg(test)]
#[path = "exit_code_tests.rs"]
mod tests;
