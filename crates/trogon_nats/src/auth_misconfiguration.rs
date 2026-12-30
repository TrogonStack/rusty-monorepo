/// Authentication settings that cannot be honored as written. Connecting
/// reports them instead of falling back to another identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthMisconfiguration {
    /// `NATS_SEED` without the `NATS_JWT` it signs for.
    SeedWithoutJwt,
    /// `NATS_USER` without a password is a token, and `NATS_TOKEN` is a second one.
    TwoTokens,
}
