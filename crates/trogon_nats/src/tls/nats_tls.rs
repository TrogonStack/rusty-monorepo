use super::ClientCertificate;
use crate::credential_value::Location;

/// Transport security for a connection. TLS is the default and verifies the
/// server against the system roots, or against `ca` in their place, and a
/// client certificate adds mutual TLS. `Disabled` is the only way to connect
/// without TLS.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NatsTls {
    Disabled,
    Enabled {
        ca: Option<Location>,
        client_cert: Option<ClientCertificate>,
    },
}

impl Default for NatsTls {
    fn default() -> Self {
        Self::Enabled {
            ca: None,
            client_cert: None,
        }
    }
}

impl NatsTls {
    pub fn description(&self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::Enabled { client_cert: None, .. } => "TLS",
            Self::Enabled {
                client_cert: Some(_), ..
            } => "mutual TLS",
        }
    }
}
