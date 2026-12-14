use std::time::Duration;

use thiserror::Error;
use trogon_claims::{CheckOutcome, CheckRequest};

#[derive(Debug, Error)]
#[non_exhaustive]
pub enum SpiceDbError {
    #[error("invalid endpoint")]
    InvalidEndpoint,
    #[error("invalid credential")]
    InvalidCredential,
    #[error("invalid timeout")]
    InvalidTimeout,
    #[error("invalid consistency token")]
    InvalidToken,
    #[error("check deadline exceeded")]
    DeadlineExceeded,
    #[error("SpiceDB RPC failed")]
    Rpc(tonic::Code),
    #[error("invalid caveat response")]
    InvalidCaveat,
    #[error("invalid check outcome")]
    Outcome(#[from] trogon_claims::OutcomeError),
    #[error("invalid context")]
    Context(#[from] trogon_claims::CaveatContextError),
}

#[derive(Clone, PartialEq, Eq)]
pub struct ZedToken(String);

impl ZedToken {
    pub fn try_new(value: impl Into<String>) -> Result<Self, SpiceDbError> {
        Ok(Self(value.into()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone)]
pub enum Consistency {
    MinimizeLatency,
    FullyConsistent,
    AtLeastAsFresh(ZedToken),
    AtExactSnapshot(ZedToken),
}

pub struct Decision {
    checked_at: ZedToken,
    outcome: CheckOutcome,
}

impl Decision {
    pub fn checked_at(&self) -> &ZedToken {
        &self.checked_at
    }

    pub fn outcome(&self) -> &CheckOutcome {
        &self.outcome
    }
}

#[derive(Clone)]
pub struct SpiceDb;

impl SpiceDb {
    pub async fn connect(_endpoint: &str, _token: &str, _timeout: Duration) -> Result<Self, SpiceDbError> {
        Ok(Self)
    }

    pub async fn check(&self, _request: &CheckRequest, _consistency: Consistency) -> Result<Decision, SpiceDbError> {
        Err(SpiceDbError::DeadlineExceeded)
    }
}
