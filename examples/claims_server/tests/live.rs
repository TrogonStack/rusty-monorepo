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

#[cfg(feature = "jetstream")]
use async_nats::jetstream;
#[cfg(feature = "jetstream")]
use async_nats::jetstream::message::PublishMessage;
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
fn both_claim_selectors_are_required_before_the_listener_starts() {
    let work = tempfile::tempdir().expect("isolated listener directory");
    for setting in ["CLAIMS_NAME_CLAIM", "CLAIMS_ROLE_CLAIM"] {
        for invalid in [None, Some("  ")] {
            let mut command = std::process::Command::new(SERVER);
            command
                .current_dir(work.path())
                .env_clear()
                .env("CLAIMS_LISTEN", "127.0.0.1:0")
                .env("CLAIMS_ALGORITHM", "ES256")
                .env("CLAIMS_ISSUER", "https://issuer.example")
                .env("CLAIMS_AUDIENCE", "documents")
                .env("CLAIMS_JWKS_URL", "https://issuer.example/keys")
                .env("CLAIMS_NAME_CLAIM", "preferred_username")
                .env("CLAIMS_ROLE_CLAIM", "roles")
                .env_remove(setting);
            if let Some(value) = invalid {
                command.env(setting, value);
            }
            let result = command.output().expect("run approval server");
            assert!(!result.status.success(), "must reject missing or blank {setting}");
            assert!(result.stdout.is_empty(), "must not start listening");
            assert!(
                String::from_utf8_lossy(&result.stderr).contains(setting),
                "identify the invalid selector"
            );
        }
    }
}

#[test]
fn invalid_settings_stop_before_listening_and_keep_values_private() {
    let work = tempfile::tempdir().expect("isolated listener directory");
    for (setting, value) in [
        ("CLAIMS_LISTEN", "0.0.0.0:0"),
        ("CLAIMS_ALGORITHM", "unexpected-algorithm"),
    ] {
        let result = std::process::Command::new(SERVER)
            .current_dir(work.path())
            .env_clear()
            .env("CLAIMS_LISTEN", "127.0.0.1:0")
            .env(setting, value)
            .output()
            .expect("run approval server");
        assert!(!result.status.success(), "must reject {setting}");
        assert!(result.stdout.is_empty(), "no listener may start on invalid settings");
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
    sqlx::query(
        "INSERT INTO documents (id, author_id) VALUES
         ('http','writer'), ('rpc','writer'), ('via-http','writer'), ('via-rpc','writer'), ('denied','writer')",
    )
    .execute(&pool)
    .await?;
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
      "services":[
        {"iss":"https://service.example","client_id":"processor","id":"workflow"},
        {"iss":"https://service.example","sub":"previous","id":"assistant"}
      ]
    }"#,
    )
    .await?;
    let mut server = Command::new(SERVER)
        .env_clear()
        .env("CLAIMS_LISTEN", "127.0.0.1:0")
        .env("CLAIMS_ALGORITHM", "ES256")
        .env("CLAIMS_ISSUER", "https://issuer.example")
        .env("CLAIMS_AUDIENCE", "documents")
        .env("CLAIMS_NAME_CLAIM", "sub")
        .env("CLAIMS_ROLE_CLAIM", "roles")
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
    assert!(
        address.ip().is_loopback(),
        "only send credentials over the loopback listener"
    );
    let clients = Clients::new(address)?;
    let direct = credential(&issuer, "external-user", None);
    let delegated = |prior_issuer: &str| {
        credential(
            &issuer,
            "external-user",
            Some(json!({
                "iss":"https://service.example","client_id":"processor",
                "act":{"iss":prior_issuer,"sub":"previous"}
            })),
        )
    };
    let pending = documents(&pool).await?;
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
        .denied(Operation::Direct, "denied", &direct, ErrorCode::PermissionDenied)
        .await?;
    assert_eq!(
        documents(&pool).await?,
        pending,
        "denials must leave every row untouched"
    );
    let emitted: bool = sqlx::query_scalar("SELECT EXISTS (SELECT FROM outbox)")
        .fetch_one(&pool)
        .await?;
    assert!(!emitted, "denials must not emit events");
    writeln!(
        io::stdout(),
        "Denied over HTTP and ConnectRPC without a write or outbox event"
    )?;
    clients
        .http(Operation::Direct, "http", &direct, StatusCode::NO_CONTENT)
        .await?;
    clients.rpc(Operation::Direct, "rpc", &direct, None).await?;
    clients
        .http(
            Operation::Delegated,
            "via-http",
            &delegated("https://service.example"),
            StatusCode::NO_CONTENT,
        )
        .await?;
    clients
        .rpc(
            Operation::Delegated,
            "via-rpc",
            &delegated("https://retired.example"),
            None,
        )
        .await?;
    verify_approvals(&pool).await?;
    assert_eq!(keys.calls(), 1, "both transports must share the issuer key cache");
    server.kill().await?;
    #[cfg(feature = "jetstream")]
    project_approvals(&pool).await?;
    Ok(())
}

async fn documents(pool: &PgPool) -> Result<Vec<(String, String, String, String)>, TestError> {
    // The row version exposes even an UPDATE that wrote the same values.
    Ok(
        sqlx::query_as("SELECT id, author_id, status, xmin::text FROM documents ORDER BY id")
            .fetch_all(pool)
            .await?,
    )
}

async fn verify_approvals(pool: &PgPool) -> Result<(), TestError> {
    let rows = documents(pool).await?;
    assert_eq!(rows.len(), 5, "approval must preserve all fixture documents");
    for (id, author, status, _) in rows {
        assert_eq!(author, "writer", "original author of {id}");
        assert_eq!(
            status,
            if id == "denied" { "pending" } else { "approved" },
            "state of {id}"
        );
    }
    let events: Vec<Value> = sqlx::query_scalar("SELECT event FROM outbox ORDER BY event->>'subject'")
        .fetch_all(pool)
        .await?;
    assert_eq!(events.len(), 4, "exactly one event per successful approval");
    for (event, id) in events.iter().zip(["http", "rpc", "via-http", "via-rpc"]) {
        let data = &event["data"];
        let actor = &data["actor"];
        assert_eq!(data["document_id"], id, "approved document in event data");
        assert_eq!(event["subject"], format!("document:{id}"), "event subject for {id}");
        match id {
            "via-http" => assert_eq!(
                actor,
                &json!({"sub":"alice","act":{"sub":"workflow","act":{"sub":"assistant"}}}),
                "delegated approval must preserve the full mapped history"
            ),
            "via-rpc" => {
                assert_eq!(actor["sub"], "alice", "represented user");
                assert_eq!(actor["act"]["sub"], "workflow", "current service");
                assert!(
                    actor["act"]["act"]["sub"]
                        .as_str()
                        .is_some_and(|s| s.starts_with("unmapped:")),
                    "the same prior subject from an unknown issuer must not resolve to the assistant"
                );
            }
            _ => assert_eq!(actor, &json!({"sub":"alice"}), "direct approval has no delegated actor"),
        }
        writeln!(io::stdout(), "approved {id} as {actor}")?;
    }
    Ok(())
}

#[cfg(feature = "jetstream")]
async fn replay_delegated_approval(pool: &PgPool, broker: &str) -> Result<(), TestError> {
    let address: SocketAddr = broker.strip_prefix("nats://").ok_or("expected NATS")?.parse()?;
    assert!(
        address.ip().is_loopback(),
        "replay requires the disposable local broker"
    );
    let event: Value = sqlx::query_scalar("SELECT event FROM outbox WHERE event->>'subject' = 'document:via-http'")
        .fetch_one(pool)
        .await?;
    let client = async_nats::ConnectOptions::new()
        .ignore_discovered_servers()
        .connect(broker)
        .await?;
    let message = PublishMessage::build()
        .expected_stream("CLAIMS_APPROVALS")
        .header("Content-Type", "application/cloudevents+json")
        .payload(serde_json::to_vec(&event)?.into());
    let receipt = jetstream::new(client)
        .send_publish("example.document.approved.v2", message)
        .await?
        .await?;
    assert_eq!(
        receipt.stream, "CLAIMS_APPROVALS",
        "the worker's stream accepted the copy"
    );
    Ok(())
}

#[cfg(feature = "jetstream")]
async fn project_approvals(pool: &PgPool) -> Result<(), TestError> {
    claims_server_example::approval::jetstream::initialize(pool).await?;
    let database = std::env::var_os("CLAIMS_POSTGRES_URL").ok_or("fixture database missing")?;
    let broker = std::env::var("CLAIMS_NATS_URL").ok().ok_or("fixture broker missing")?;
    for (pass, expected) in [
        ("deliver", "JetStream published=4 applied=4 duplicates=0"),
        ("restart", "JetStream published=0 applied=0 duplicates=1"),
    ] {
        if pass == "restart" {
            timeout(Duration::from_secs(10), replay_delegated_approval(pool, &broker)).await??;
        }
        let worker = timeout(
            Duration::from_secs(20),
            Command::new(env!("CARGO_BIN_EXE_claims-events"))
                .env_clear()
                .env("CLAIMS_POSTGRES_URL", &database)
                .env("CLAIMS_NATS_URL", &broker)
                .kill_on_drop(true)
                .output(),
        )
        .await??;
        assert!(worker.status.success(), "worker failed on {pass}");
        assert_eq!(
            std::str::from_utf8(&worker.stdout)?.trim(),
            expected,
            "delivery counts on {pass}"
        );
        writeln!(io::stdout(), "{expected}")?;
        let projected: (i64, i64, i64) = sqlx::query_as(
            "SELECT count(*), (SELECT count(*) FROM approval_inbox), (SELECT count(*) FROM approval_totals)
             FROM outbox o
             JOIN approval_inbox i ON i.source = o.event->>'source' AND i.event_id = o.id::text
             JOIN approval_totals t ON t.document_id = i.document_id
             WHERE o.delivered_at IS NOT NULL AND i.actor = o.event->'data'->'actor'
             AND i.document_id = o.event->'data'->>'document_id' AND t.approvals = 1",
        )
        .fetch_one(pool)
        .await?;
        assert_eq!(projected, (4, 4, 4), "one projection per approval on {pass}");
    }
    Ok(())
}
