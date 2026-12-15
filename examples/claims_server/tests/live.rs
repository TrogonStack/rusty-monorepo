//! Start the actual listener as a child process and drive it from both clients.

#[path = "support/clients.rs"]
mod clients;
#[path = "../../../crates/trogon_claims_jwt/tests/support/mod.rs"]
pub mod jwks;
#[path = "support/spice.rs"]
mod spice;

use std::io::{self, Write};
use std::net::SocketAddr;
use std::process::Stdio;
use std::time::Duration;

use claims_server_example::approval::outbox;
use connectrpc::ErrorCode;
use http::{HeaderMap, StatusCode};
use serde_json::{json, Value};
use sqlx::PgPool;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::time::timeout;

use clients::{credential, Clients, Operation};

type TestError = Box<dyn std::error::Error + Send + Sync>;
const SERVER: &str = env!("CARGO_BIN_EXE_claims-approvals");

#[test]
fn invalid_settings_stop_before_listening_and_keep_values_private() {
    for (setting, value) in [
        ("CLAIMS_LISTEN", "0.0.0.0:0"),
        ("CLAIMS_ALGORITHM", "unexpected-algorithm"),
    ] {
        let result = std::process::Command::new(SERVER)
            .env_clear()
            .env("CLAIMS_LISTEN", "127.0.0.1:0")
            .env(setting, value)
            .output()
            .expect("run approval server");
        assert!(!result.status.success(), "must reject {setting}");
        assert!(result.stdout.is_empty());
        let diagnostic = String::from_utf8(result.stderr).expect("text");
        assert!(diagnostic.contains(setting), "identify the invalid setting");
        assert!(!diagnostic.contains(value), "omit the supplied value");
    }
}

#[tokio::test]
#[ignore = "requires fresh PostgreSQL and SpiceDB via mise run claims:approval -- live"]
async fn configured_server_resolves_external_identities_on_both_transports() -> Result<(), TestError> {
    let endpoint = std::env::var("CLAIMS_SPICEDB_ENDPOINT")?;
    let token = std::env::var("CLAIMS_SPICEDB_TOKEN")
        .ok()
        .ok_or("fixture credential missing")?;
    spice::seed(&endpoint, &token).await?;
    let db = std::env::var("CLAIMS_POSTGRES_URL")
        .ok()
        .ok_or("fixture database missing")?;
    let pool = PgPool::connect(&db).await?;
    outbox::initialize(&pool).await?;
    sqlx::query("INSERT INTO documents (id, author_id) VALUES ('http','writer'), ('rpc','writer'), ('via-http','writer'), ('via-rpc','writer')")
        .execute(&pool).await?;
    let issuer = jwks::Issuer::new("live");
    let keys = jwks::Server::new(&issuer.body()).await;
    let files = tempfile::tempdir()?;
    let root = files.path().join("issuer.der");
    let directory = files.path().join("directory.json");
    tokio::fs::write(&root, keys.root_der()).await?;
    tokio::fs::write(
        &directory,
        r#"{
      "users":[{"iss":"https://issuer.example","sub":"external-user","id":"alice"}],
      "services":[{"iss":"https://service.example","client_id":"processor","id":"workflow"}]
    }"#,
    )
    .await?;
    let mut server = Command::new(SERVER)
        .env_clear()
        .env("CLAIMS_LISTEN", "127.0.0.1:0")
        .env("CLAIMS_ALGORITHM", "ES256")
        .env("CLAIMS_ISSUER", "https://issuer.example")
        .env("CLAIMS_AUDIENCE", "documents")
        .env("CLAIMS_JWKS_URL", &keys.url)
        .env("CLAIMS_ROOT_DER", root)
        .env("CLAIMS_DIRECTORY", directory)
        .env("CLAIMS_SPICEDB_ENDPOINT", endpoint)
        .env("CLAIMS_SPICEDB_TOKEN", token)
        .env("CLAIMS_POSTGRES_URL", db)
        .kill_on_drop(true)
        .stdout(Stdio::piped())
        .spawn()?;
    let mut lines = BufReader::new(server.stdout.take().ok_or("missing output")?).lines();
    let ready = timeout(Duration::from_secs(15), lines.next_line())
        .await??
        .ok_or("server exited before listening")?;
    let address: SocketAddr = ready
        .strip_prefix("Listening on http://")
        .ok_or("expected listener address")?
        .parse()?;
    assert!(address.ip().is_loopback());
    let clients = Clients::new(address)?;
    let direct = credential(&issuer, "external-user", None);
    let delegated = credential(
        &issuer,
        "external-user",
        Some(json!({
            "iss":"https://service.example","client_id":"processor",
            "act":{"iss":"https://retired.example","sub":"previous"}
        })),
    );
    clients
        .denied(Operation::Private, "http", &HeaderMap::new(), ErrorCode::NotFound)
        .await?;
    clients
        .denied(
            Operation::Direct,
            "http",
            &credential(&issuer, "account-a", None),
            ErrorCode::PermissionDenied,
        )
        .await?;
    let unknown = credential(
        &issuer,
        "external-user",
        Some(json!({"iss":"https://other.example","client_id":"processor"})),
    );
    clients
        .denied(Operation::Delegated, "via-http", &unknown, ErrorCode::PermissionDenied)
        .await?;
    clients
        .http(Operation::Direct, "http", &direct, StatusCode::NO_CONTENT)
        .await?;
    clients.rpc(Operation::Direct, "rpc", &direct, None).await?;
    clients
        .http(Operation::Delegated, "via-http", &delegated, StatusCode::NO_CONTENT)
        .await?;
    clients.rpc(Operation::Delegated, "via-rpc", &delegated, None).await?;
    let events: Vec<Value> = sqlx::query_scalar("SELECT event FROM outbox ORDER BY event->>'subject'")
        .fetch_all(&pool)
        .await?;
    assert_eq!(events.len(), 4);
    for event in events {
        let data = &event["data"];
        let actor = &data["actor"];
        assert_eq!(actor["sub"], "alice");
        if data["document_id"].as_str().expect("id").starts_with("via-") {
            assert_eq!(actor["act"]["sub"], "workflow");
            assert!(actor["act"]["act"]["sub"]
                .as_str()
                .is_some_and(|id| id.starts_with("unmapped:")));
        } else {
            assert!(actor.get("act").is_none());
        }
        writeln!(io::stdout(), "approved {} as {actor}", data["document_id"])?;
    }
    assert_eq!(keys.calls(), 1);
    server.kill().await?;
    #[cfg(feature = "jetstream")]
    project_approvals(&pool).await?;
    Ok(())
}

#[cfg(feature = "jetstream")]
async fn project_approvals(pool: &PgPool) -> Result<(), TestError> {
    claims_server_example::approval::jetstream::initialize(pool).await?;
    let database = std::env::var_os("CLAIMS_POSTGRES_URL").ok_or("fixture database missing")?;
    let broker = std::env::var_os("CLAIMS_NATS_URL").ok_or("fixture broker missing")?;
    for pass in ["deliver", "restart"] {
        let status = timeout(
            Duration::from_secs(20),
            Command::new(env!("CARGO_BIN_EXE_claims-events"))
                .env_clear()
                .env("CLAIMS_POSTGRES_URL", &database)
                .env("CLAIMS_NATS_URL", &broker)
                .kill_on_drop(true)
                .status(),
        )
        .await??;
        assert!(status.success(), "worker failed on {pass}");
        let projected: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM outbox o
             JOIN approval_inbox i ON i.source = o.event->>'source' AND i.event_id = o.id::text
             JOIN approval_totals t ON t.document_id = i.document_id
             WHERE o.delivered_at IS NOT NULL AND i.actor = o.event->'data'->'actor'
             AND i.document_id = o.event->'data'->>'document_id' AND t.approvals = 1",
        )
        .fetch_one(pool)
        .await?;
        assert_eq!(projected, 4, "one projection per approval on {pass}");
    }
    Ok(())
}
