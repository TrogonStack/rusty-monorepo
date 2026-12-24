#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// How the attempts behind one key came out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AttemptTally {
    pub(super) attempts: u32,
    pub(super) pass_count: u32,
}

impl AttemptTally {
    pub fn parse(attempts: u32, pass_count: u32) -> Result<Self, String> {
        if attempts == 0 {
            return Err("a key nobody attempted has no outcome to tally".to_string());
        }
        if pass_count > attempts {
            return Err(format!(
                "{pass_count} passes across {attempts} attempts counts outcomes that were never drawn"
            ));
        }
        Ok(Self { attempts, pass_count })
    }

    pub fn attempts(self) -> u32 {
        self.attempts
    }

    pub fn pass_count(self) -> u32 {
        self.pass_count
    }

    pub fn fail_count(self) -> u32 {
        self.attempts - self.pass_count
    }

    /// Whether the attempts disagreed with each other, which is the whole of what flaky
    /// means: a check that always fails is broken, not unstable.
    pub fn is_split(self) -> bool {
        self.pass_count > 0 && self.pass_count < self.attempts
    }

    pub fn flakiness_ratio(self) -> FlakinessRatio {
        FlakinessRatio::parse(f64::from(self.fail_count()) / f64::from(self.attempts))
            .expect("a share of the attempts drawn lies within 0.0..=1.0")
    }
}
