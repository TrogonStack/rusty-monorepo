use super::IncompleteClientCertificate;

/// TLS settings that cannot be honored as written. Connecting reports them
/// instead of choosing a transport on the caller's behalf.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TlsMisconfiguration {
    IncompleteClientCertificate(IncompleteClientCertificate),
    UnrecognizedDisabledValue(String),
    DisabledAlongside(&'static str),
}
