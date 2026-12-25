use crate::credential_value::CredentialValue;

/// A token and the variable it came from, so an error names the right one.
#[derive(Debug, Clone)]
pub struct NatsToken {
    pub value: CredentialValue,
    /// `NATS_TOKEN`, or `NATS_USER` when a user without a password is the token.
    pub setting: &'static str,
}
