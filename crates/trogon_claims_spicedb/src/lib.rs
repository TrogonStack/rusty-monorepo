#![doc = include_str!("../README.md")]

mod protocol;

use std::net::IpAddr;
use std::time::Duration;

use http::Uri;
use spicedb_grpc_tonic::v1::permissions_service_client::PermissionsServiceClient;
use thiserror::Error;
use tokio::time::{timeout, Instant};
use tonic::metadata::AsciiMetadataValue;
use tonic::transport::{Channel, ClientTlsConfig, Endpoint};
use tonic::{Code, Request};
use trogon_claims::{CheckOutcome, CheckRequest};

/// Local validation, network and protocol failures. A denial is a successful
/// check with a [`CheckOutcome::NoPermission`] outcome.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum SpiceDbError {
    #[error("expected an HTTPS origin or a loopback IP HTTP origin")]
    InvalidEndpoint,
    #[error("invalid SpiceDB service credential")]
    InvalidCredential,
    #[error("expected a positive timeout representable in a gRPC deadline")]
    InvalidTimeout,
    #[error("missing or empty consistency token")]
    InvalidToken,
    #[error("SpiceDB connection failed")]
    Transport(#[from] tonic::transport::Error),
    #[error("SpiceDB deadline exceeded")]
    DeadlineExceeded,
    #[error("SpiceDB RPC failed with {0}")]
    Rpc(Code),
    #[error("inconsistent caveat response")]
    InvalidCaveat,
    #[error("invalid check outcome")]
    Outcome(#[from] trogon_claims::OutcomeError),
    #[error("invalid context")]
    Context(#[from] trogon_claims::CaveatContextError),
}

/// An opaque revision returned by SpiceDB. Keep the value with the resource
/// whose relationships were written.
#[derive(Clone, PartialEq, Eq)]
pub struct ZedToken(String);

impl ZedToken {
    /// Restore a saved revision or import the token from a relationship write.
    pub fn try_new(value: impl Into<String>) -> Result<Self, SpiceDbError> {
        let value = value.into();
        if value.trim().is_empty() {
            return Err(SpiceDbError::InvalidToken);
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The snapshot requirement sent to SpiceDB for an individual check.
#[derive(Clone)]
pub enum Consistency {
    /// Permit a cached snapshot that can predate recent relationship changes.
    MinimizeLatency,
    /// Require the latest available data.
    FullyConsistent,
    /// Require the given revision or a later snapshot.
    AtLeastAsFresh(ZedToken),
    /// Require the exact revision. The server can reject expired snapshots.
    AtExactSnapshot(ZedToken),
}

/// A permission decision and its snapshot. Only [`CheckOutcome::HasPermission`]
/// grants access.
#[must_use]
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

/// Required service settings for [`SpiceDb::connect`].
pub struct SpiceDbConfig<'a> {
    /// HTTPS origin, or an HTTP loopback IP for a local fixture.
    pub endpoint: &'a str,
    /// SpiceDB's service credential, without the Bearer prefix.
    pub service_credential: &'a str,
    /// Positive time limit for the initial connection and each individual RPC.
    pub deadline: Duration,
}

/// A client for the Authzed v1 CheckPermission RPC. Clones share the channel.
#[derive(Clone)]
pub struct SpiceDb {
    client: PermissionsServiceClient<Channel>,
    authorization: AsciiMetadataValue,
    deadline: Duration,
}

fn endpoint(address: &str) -> Result<Endpoint, SpiceDbError> {
    let Ok(uri) = address.parse::<Uri>() else {
        return Err(SpiceDbError::InvalidEndpoint);
    };
    let authority = uri.authority().ok_or(SpiceDbError::InvalidEndpoint)?;
    let host = authority.host();
    if address.contains('#')
        || authority.as_str().contains('@')
        || host.is_empty()
        || uri.path() != "/"
        || uri.query().is_some()
    {
        return Err(SpiceDbError::InvalidEndpoint);
    }
    let ip = host
        .strip_prefix('[')
        .and_then(|value| value.strip_suffix(']'))
        .unwrap_or(host);
    match uri.scheme_str() {
        Some("https") => Ok(Endpoint::from(uri).tls_config(ClientTlsConfig::new().with_native_roots())?),
        Some("http") if ip.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback()) => Ok(Endpoint::from(uri)),
        _ => Err(SpiceDbError::InvalidEndpoint),
    }
}

fn authorization(token: &str) -> Result<AsciiMetadataValue, SpiceDbError> {
    if token.is_empty() || !token.bytes().all(|byte| byte.is_ascii_graphic()) {
        return Err(SpiceDbError::InvalidCredential);
    }
    let Ok(mut header) = format!("Bearer {token}").parse::<AsciiMetadataValue>() else {
        return Err(SpiceDbError::InvalidCredential);
    };
    header.set_sensitive(true);
    Ok(header)
}

impl SpiceDb {
    /// Connect using [`SpiceDbConfig`]. The client owns its copy of the settings.
    ///
    /// Positional arguments make it easy to swap the endpoint and credential.
    ///
    /// ```compile_fail
    /// use std::time::Duration;
    /// use trogon_claims_spicedb::SpiceDb;
    ///
    /// async fn connect(endpoint: &str, service_credential: &str) {
    ///     let _ = SpiceDb::connect(service_credential, endpoint, Duration::from_secs(2)).await;
    /// }
    /// ```
    pub async fn connect(config: SpiceDbConfig<'_>) -> Result<Self, SpiceDbError> {
        let deadline = config.deadline;
        // gRPC encodes at most eight digits, with hours as its largest unit.
        if deadline.is_zero() || deadline.as_secs() / 3600 > 99_999_999 {
            return Err(SpiceDbError::InvalidTimeout);
        }
        let authorization = authorization(config.service_credential)?;
        let endpoint = endpoint(config.endpoint)?.connect_timeout(deadline);
        let Ok(channel) = timeout(deadline, endpoint.connect()).await else {
            return Err(SpiceDbError::DeadlineExceeded);
        };
        Ok(Self {
            client: PermissionsServiceClient::new(channel?),
            authorization,
            deadline,
        })
    }

    /// Check the request's resource, permission, subject and optional caveat
    /// context. The local deadline also bounds channel readiness and decoding.
    pub async fn check(&self, request: &CheckRequest, consistency: Consistency) -> Result<Decision, SpiceDbError> {
        let mut rpc = Request::new(protocol::encode(request, consistency)?);
        rpc.set_timeout(self.deadline);
        rpc.metadata_mut().insert("authorization", self.authorization.clone());
        let mut client = self.client.clone();
        let started = Instant::now();
        match timeout(self.deadline, client.check_permission(rpc)).await {
            Ok(Ok(response)) => protocol::decode(response.into_inner()),
            // Tonic can report its own transport timer as Cancelled.
            Ok(Err(status)) if status.code() == Code::Cancelled && started.elapsed() >= self.deadline => {
                Err(SpiceDbError::DeadlineExceeded)
            }
            Ok(Err(status)) if status.code() != Code::DeadlineExceeded => Err(SpiceDbError::Rpc(status.code())),
            _ => Err(SpiceDbError::DeadlineExceeded),
        }
    }
}
