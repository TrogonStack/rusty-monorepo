//! Serve the approval example on a plaintext loopback listener until Ctrl-C.

use std::env;
use std::io::{self, Write};
use std::net::SocketAddr;
use std::process::ExitCode;
use std::time::Duration;

use claims_server_example::approval::{routes_with_directory, DirectoryError, InMemoryDirectory};
use sqlx::PgPool;
use thiserror::Error;
use tokio::net::TcpListener;
use trogon_claims::{ClaimType, NameClaimType, RoleClaimType, ValueObjectError};
use trogon_claims_jwt::{ConfigurationError, JwksConfig, JwksVerifier, SigningAlgorithm};
use trogon_claims_middleware::BearerAuth;
use trogon_claims_spicedb::{SpiceDb, SpiceDbConfig, SpiceDbError};

#[derive(Debug, Error)]
enum ServerError {
    #[error("missing or invalid setting {0}")]
    Setting(&'static str),
    #[error("CLAIMS_LISTEN must be a loopback IP and port")]
    Listen,
    #[error("CLAIMS_ALGORITHM must be ES256 or RS256")]
    Algorithm,
    #[error("invalid claim selector {0}")]
    Selector(&'static str, #[source] ValueObjectError),
    #[error("cannot read CLAIMS_ROOT_DER")]
    Certificate(#[source] io::Error),
    #[error("check CLAIMS_JWKS_URL and CLAIMS_ROOT_DER")]
    Verifier(#[from] ConfigurationError),
    #[error("cannot read CLAIMS_DIRECTORY")]
    DirectoryFile(#[source] io::Error),
    #[error("invalid CLAIMS_DIRECTORY mapping")]
    Directory(#[from] DirectoryError),
    #[error("cannot configure SpiceDB")]
    Permissions(#[from] SpiceDbError),
    #[error("cannot connect to PostgreSQL")]
    Storage(#[from] sqlx::Error),
    #[error("approval listener I/O failed")]
    Listener(#[from] io::Error),
}

fn required(name: &'static str) -> Result<String, ServerError> {
    env::var(name)
        .ok()
        .filter(|value| !value.trim().is_empty())
        .ok_or(ServerError::Setting(name))
}

fn listener_address() -> Result<SocketAddr, ServerError> {
    required("CLAIMS_LISTEN")?
        .parse::<SocketAddr>()
        .ok()
        .filter(|address| address.ip().is_loopback())
        .ok_or(ServerError::Listen)
}

fn selector(name: &'static str) -> Result<ClaimType, ServerError> {
    ClaimType::try_new(required(name)?).map_err(|source| ServerError::Selector(name, source))
}

async fn verifier() -> Result<JwksVerifier, ServerError> {
    let signing_algorithm = match required("CLAIMS_ALGORITHM")?.as_str() {
        "ES256" => SigningAlgorithm::Es256,
        "RS256" => SigningAlgorithm::Rs256,
        _ => return Err(ServerError::Algorithm),
    };
    let mut builder = JwksVerifier::builder(JwksConfig {
        issuer: &required("CLAIMS_ISSUER")?,
        audience: &required("CLAIMS_AUDIENCE")?,
        jwks_url: &required("CLAIMS_JWKS_URL")?,
        signing_algorithm,
        name_claim_type: NameClaimType::new(selector("CLAIMS_NAME_CLAIM")?),
        role_claim_type: RoleClaimType::new(selector("CLAIMS_ROLE_CLAIM")?),
    });
    if let Some(path) = env::var_os("CLAIMS_ROOT_DER") {
        let root = tokio::fs::read(path).await.map_err(ServerError::Certificate)?;
        builder = builder.trusted_root_der(&root);
    }
    Ok(builder.build()?)
}

async fn serve() -> Result<(), ServerError> {
    let address = listener_address()?;
    let auth = BearerAuth::new(verifier().await?);
    let json = tokio::fs::read_to_string(required("CLAIMS_DIRECTORY")?)
        .await
        .map_err(ServerError::DirectoryFile)?;
    let directory = InMemoryDirectory::from_json(&json)?;
    let permissions = SpiceDb::connect(SpiceDbConfig {
        endpoint: &required("CLAIMS_SPICEDB_ENDPOINT")?,
        service_credential: &required("CLAIMS_SPICEDB_TOKEN")?,
        deadline: Duration::from_secs(5),
    })
    .await?;
    let pool = PgPool::connect(&required("CLAIMS_POSTGRES_URL")?).await?;
    let app = routes_with_directory(auth, permissions, pool, directory);
    let listener = TcpListener::bind(address).await?;
    writeln!(io::stdout(), "Listening on http://{}", listener.local_addr()?)?;
    axum::serve(listener, app)
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    Ok(())
}

#[tokio::main]
async fn main() -> ExitCode {
    // Only print static diagnostics. Backend errors can include connection details.
    match serve().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            let _ = writeln!(io::stderr(), "claims-approvals: {message}");
            ExitCode::FAILURE
        }
    }
}
