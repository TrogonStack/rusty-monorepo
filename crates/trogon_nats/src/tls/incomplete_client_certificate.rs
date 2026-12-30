use super::{ENV_NATS_CERT, ENV_NATS_KEY};

/// A client certificate configured without its counterpart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IncompleteClientCertificate {
    MissingCert,
    MissingKey,
}

impl IncompleteClientCertificate {
    pub fn missing_setting(self) -> &'static str {
        match self {
            Self::MissingCert => ENV_NATS_CERT,
            Self::MissingKey => ENV_NATS_KEY,
        }
    }

    pub fn present_setting(self) -> &'static str {
        match self {
            Self::MissingCert => ENV_NATS_KEY,
            Self::MissingKey => ENV_NATS_CERT,
        }
    }
}
