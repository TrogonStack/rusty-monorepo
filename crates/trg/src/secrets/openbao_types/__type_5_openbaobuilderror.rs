#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, thiserror::Error)]
pub enum OpenBaoBuildError {
    #[error("`addr` must start with `http://` or `https://`, got `{0}`")]
    Scheme(String),

    #[error(
        "`addr` must use `https://` for a remote OpenBao, got `{0}`: the token travels in an \
         `X-Vault-Token` header, so plain `http://` would put it on the wire in cleartext. \
         Plain `http://` is accepted only for a loopback address."
    )]
    Insecure(String),

    #[error("could not read `ca_cert_file` at `{path}`: {cause}")]
    CaCertRead {
        path: PathBuf,
        #[source]
        cause: std::io::Error,
    },

    #[error("`ca_cert_file` at `{path}` is not a PEM certificate: {cause}")]
    CaCertParse {
        path: PathBuf,
        #[source]
        cause: reqwest::Error,
    },

    #[error(
        "`ca_cert_file` at `{path}` holds no PEM certificate: pinning to it would trust nothing, \
         and every request would fail the handshake"
    )]
    CaCertEmpty { path: PathBuf },

    #[error("could not build an HTTP client for the openbao backend: {0}")]
    Client(#[source] reqwest::Error),

    #[error("`{field}` must match [A-Za-z0-9._-] and be neither empty, `.`, nor `..`, got `{value}`")]
    Segment { field: &'static str, value: String },
}

impl OpenBaoBuildError {
    /// Whether the failure comes from this machine rather than from the
    /// config, so that another machine with the same config would build.
    ///
    /// A `ca_cert_file` this host cannot open is the one such case. A file
    /// that was read but is not a usable certificate is wrong wherever it is
    /// read, and so is every malformed or unsafe value. A client that cannot be
    /// constructed is left as a stop because nothing says it is host-specific.
    pub fn is_machine_local(&self) -> bool {
        match self {
            Self::CaCertRead { .. } => true,
            Self::Scheme(_)
            | Self::Insecure(_)
            | Self::CaCertParse { .. }
            | Self::CaCertEmpty { .. }
            | Self::Client(_)
            | Self::Segment { .. } => false,
        }
    }
}
