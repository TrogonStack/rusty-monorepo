use crate::credential_value::Location;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientCertificate {
    pub cert: Location,
    pub key: Location,
}
