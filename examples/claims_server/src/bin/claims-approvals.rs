//! Serve the approval example on a plaintext loopback listener until Ctrl-C.

use std::env;
use std::io::{self, Write};
use std::net::SocketAddr;
use std::process::ExitCode;
use std::time::Duration;

use claims_server_example::approval::{routes_with_directory, InMemoryDirectory};
use sqlx::PgPool;
use tokio::net::TcpListener;
use trogon_claims_jwt::{JwksConfig, JwksVerifier, SigningAlgorithm};
use trogon_claims_middleware::BearerAuth;
use trogon_claims_spicedb::{SpiceDb, SpiceDbConfig};

fn required(name: &'static str) -> Result<String, &'static str> {
    env::var(name).ok().filter(|value| !value.trim().is_empty()).ok_or(name)
}

fn listener_address() -> Result<SocketAddr, &'static str> {
    required("CLAIMS_LISTEN")?
        .parse::<SocketAddr>()
        .ok()
        .filter(|address| address.ip().is_loopback())
        .ok_or("CLAIMS_LISTEN must be a loopback IP and port")
}

fn verifier() -> Result<JwksVerifier, &'static str> {
    let signing_algorithm = match required("CLAIMS_ALGORITHM")?.as_str() {
        "ES256" => SigningAlgorithm::Es256,
        "RS256" => SigningAlgorithm::Rs256,
        _ => return Err("CLAIMS_ALGORITHM must be ES256 or RS256"),
    };
    let mut builder = JwksVerifier::builder(JwksConfig {
        issuer: &required("CLAIMS_ISSUER")?,
        audience: &required("CLAIMS_AUDIENCE")?,
        jwks_url: &required("CLAIMS_JWKS_URL")?,
        signing_algorithm,
    });
    if let Some(path) = env::var_os("CLAIMS_ROOT_DER") {
        let root = std::fs::read(path).ok().ok_or("cannot read CLAIMS_ROOT_DER")?;
        builder = builder.trusted_root_der(&root);
    }
    builder.build().ok().ok_or("check CLAIMS_JWKS_URL and CLAIMS_ROOT_DER")
}

fn directory() -> Result<InMemoryDirectory, &'static str> {
    let json = std::fs::read_to_string(required("CLAIMS_DIRECTORY")?)
        .ok()
        .ok_or("cannot read CLAIMS_DIRECTORY")?;
    InMemoryDirectory::from_json(&json)
        .ok()
        .ok_or("invalid CLAIMS_DIRECTORY mapping")
}

async fn serve() -> Result<(), &'static str> {
    let address = listener_address()?;
    let auth = BearerAuth::new(verifier()?);
    let directory = directory()?;
    let permissions = SpiceDb::connect(SpiceDbConfig {
        endpoint: &required("CLAIMS_SPICEDB_ENDPOINT")?,
        service_credential: &required("CLAIMS_SPICEDB_TOKEN")?,
        deadline: Duration::from_secs(5),
    })
    .await
    .ok()
    .ok_or("cannot configure SpiceDB")?;
    let pool = PgPool::connect(&required("CLAIMS_POSTGRES_URL")?)
        .await
        .ok()
        .ok_or("cannot connect to PostgreSQL")?;
    let app = routes_with_directory(auth, permissions, pool, directory);
    let listener = TcpListener::bind(address)
        .await
        .ok()
        .ok_or("cannot bind CLAIMS_LISTEN")?;
    let bound = listener.local_addr().ok().ok_or("cannot read listener address")?;
    writeln!(io::stdout(), "Listening on http://{bound}")
        .ok()
        .ok_or("cannot report listener address")?;
    axum::serve(listener, app)
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
        .ok()
        .ok_or("approval server failed")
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
