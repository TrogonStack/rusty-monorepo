//! Run with `mise run claims:approval -- dpop` on fresh loopback services.

#[path = "../../../crates/trogon_claims_jwt/tests/support/dpop.rs"]
mod dpop;
#[path = "support/https.rs"]
mod https;
#[path = "../../../crates/trogon_claims_jwt/tests/support/mod.rs"]
pub mod jwks;
#[path = "support/spice.rs"]
mod spice;

use std::io::{self, Write};
use std::num::NonZeroUsize;
use std::time::Duration;

use claims_server_example::approval::{dpop_routes, outbox, InMemoryDirectory};
use http::header::WWW_AUTHENTICATE;
use http::StatusCode;
use serde_json::{json, Value};
use sqlx::PgPool;
use tokio::net::TcpListener;
use trogon_claims_jwt::{DpopVerifier, SigningAlgorithm};
use trogon_claims_spicedb::{SpiceDb, SpiceDbConfig};

type TestError = Box<dyn std::error::Error + Send + Sync>;

async fn snapshot(pool: &PgPool) -> Result<(String, String, Vec<Value>), sqlx::Error> {
    sqlx::query_as(
        "SELECT status, xmin::text, ARRAY(SELECT event FROM outbox ORDER BY id)
         FROM documents WHERE id = 'http'",
    )
    .fetch_one(pool)
    .await
}

async fn exercise(endpoint: &https::Endpoint, issuer: &jwks::Issuer, pool: &PgPool) -> Result<(), TestError> {
    let client = dpop::Client::new(&endpoint.url);
    let mut token = client.claims();
    token["sub"] = json!("account-a");
    let pending = snapshot(pool).await?;
    let mut bearer = token.clone();
    bearer.as_object_mut().expect("claims").remove("cnf");
    let missing = endpoint.post(issuer.sign(&bearer)).await?;
    assert_eq!(missing.status(), StatusCode::UNAUTHORIZED, "reject plain bearer");
    assert_eq!(missing.headers()[WWW_AUTHENTICATE], "DPoP", "require a proof");
    for (member, value) in [("htm", json!("GET")), ("htu", json!(format!("{}/other", endpoint.url)))] {
        let wrong = client.headers(issuer, &token, |proof| proof[member] = value);
        assert_eq!(
            endpoint.post(wrong).await?.status(),
            StatusCode::UNAUTHORIZED,
            "check {member}"
        );
    }
    let mut delegated = token.clone();
    delegated["act"] = json!({"iss":"https://services.example","sub":"app-1"});
    let mut unauthorized = token.clone();
    unauthorized["sub"] = json!("account-b");
    for (claims, id) in [(delegated, "delegated"), (unauthorized, "no-grant")] {
        let denied = client.headers(issuer, &claims, |proof| proof["jti"] = json!(id));
        assert_eq!(
            endpoint.post(denied).await?.status(),
            StatusCode::FORBIDDEN,
            "deny {id}"
        );
    }
    assert_eq!(snapshot(pool).await?, pending, "denials must leave no writes");

    let headers = client.headers(issuer, &token, |_| {});
    let accepted = endpoint.post(headers.clone()).await?;
    assert_eq!(accepted.status(), StatusCode::NO_CONTENT, "approve the document");
    let approved = snapshot(pool).await?;
    assert_eq!(approved.0, "approved", "commit the status");
    assert_eq!(approved.2.len(), 1, "commit one outbox event");
    assert_eq!(
        approved.2[0]["data"],
        json!({"document_id":"http","actor":{"sub":"alice"}}),
        "attribute the approval to the mapped user"
    );

    let replay = endpoint.post(headers).await?;
    assert_eq!(replay.status(), StatusCode::UNAUTHORIZED, "reject the repeated proof");
    assert_eq!(
        replay.headers()[WWW_AUTHENTICATE],
        r#"DPoP error="invalid_token""#,
        "challenge the replay before checking document status"
    );
    assert_eq!(
        snapshot(pool).await?,
        approved,
        "preserve the row version and original event"
    );
    let fresh = client.headers(issuer, &token, |proof| proof["jti"] = json!("fresh"));
    assert_eq!(
        endpoint.post(fresh).await?.status(),
        StatusCode::CONFLICT,
        "a fresh proof reaches the already-approved document"
    );
    assert_eq!(
        snapshot(pool).await?,
        approved,
        "a conflict also leaves both rows untouched"
    );
    writeln!(
        io::stdout().lock(),
        "HTTPS DPoP approval=204 replay=401 fresh=409 events=1"
    )?;
    Ok(())
}

#[tokio::test]
#[ignore = "requires fresh PostgreSQL and SpiceDB via mise run claims:approval -- dpop"]
async fn replay_is_rejected_before_the_approval_transaction_over_https() -> Result<(), TestError> {
    let endpoint = std::env::var("CLAIMS_SPICEDB_ENDPOINT")?;
    let token = std::env::var("CLAIMS_SPICEDB_TOKEN")
        .ok()
        .ok_or("missing fixture credential")?;
    spice::seed(&endpoint, &token).await?;
    let permissions = SpiceDb::connect(SpiceDbConfig {
        endpoint: &endpoint,
        service_credential: &token,
        deadline: Duration::from_secs(5),
    })
    .await?;
    let db = std::env::var("CLAIMS_POSTGRES_URL")
        .ok()
        .ok_or("missing fixture database")?;
    let pool = PgPool::connect(&db).await?;
    outbox::initialize(&pool).await?;
    sqlx::query("INSERT INTO documents (id, author_id) VALUES ('http','writer')")
        .execute(&pool)
        .await?;
    let issuer = jwks::Issuer::new("approval");
    let keys = jwks::Server::new(&issuer.body()).await;
    let verifier = DpopVerifier::new(
        keys.builder(SigningAlgorithm::Es256).build()?,
        NonZeroUsize::new(8).expect("capacity"),
    );
    let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
    let authority = listener.local_addr()?.to_string().parse()?;
    let directory = InMemoryDirectory::from_json(include_str!("../directory.json"))?;
    let router = dpop_routes(verifier, authority, permissions, pool.clone(), directory);
    let endpoint = https::Endpoint::new(listener, router, "/documents/http/approve")?;
    exercise(&endpoint, &issuer, &pool).await
}
