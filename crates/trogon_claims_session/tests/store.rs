use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::Connection;
use sha2::{Digest, Sha256};
use tempfile::tempdir;
use trogon_claims::{
    AuthenticationType, DynamicClaims, Identity, IngestProfile, NameClaimType, Principal, RawClaims, RoleClaimType,
    WellKnownClaim,
};
use trogon_claims_session::{SessionError, SessionToken, SqliteSessions};

fn at(seconds: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(seconds)
}

fn ingest(json: &[u8]) -> Principal {
    let profile = IngestProfile::new(
        AuthenticationType::try_new("jwt").expect("scheme"),
        NameClaimType::new(WellKnownClaim::Sub.into()),
        RoleClaimType::new(WellKnownClaim::Roles.into()),
    );
    let raw = RawClaims::from_slice(json).expect("claims");
    Identity::<DynamicClaims>::ingest(&raw, &profile)
        .expect("principal")
        .into_principal()
}

fn principal() -> Principal {
    ingest(br#"{"iss":"directory","sub":"reader","exp":500,"cnf":{"x5t#S256":"AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA"}}"#)
}

#[tokio::test]
async fn require_a_valid_client_certificate_binding() {
    let store = SqliteSessions::open_with_clock(":memory:", || at(100))
        .await
        .expect("open");
    for raw in [
        br#"{"iss":"directory","sub":"reader"}"#.as_slice(),
        br#"{"iss":"directory","sub":"reader","cnf":{"jkt":"dpop"}}"#,
        br#"{"iss":"directory","sub":"reader","cnf":{"x5t#S256":"short"}}"#,
    ] {
        assert!(
            matches!(store.issue(&ingest(raw), at(200)).await, Err(SessionError::Invalid)),
            "unusable binding"
        );
    }
}

#[tokio::test]
async fn revocation_survives_reopening_and_only_a_digest_is_stored() {
    let dir = tempdir().expect("temporary directory");
    let path = dir.path().join("sessions.db");
    let store = SqliteSessions::open_with_clock(&path, || at(100)).await.expect("open");
    let token = store.issue(&principal(), at(200)).await.expect("issue bound session");
    let other = store
        .issue(&principal(), at(200))
        .await
        .expect("issue independent session");
    assert!(
        token.expose_for_authorization() != other.expose_for_authorization(),
        "independent handles"
    );
    drop(store);
    let db = Connection::open(&path).expect("inspect");
    let count: i64 = db
        .query_row("SELECT count(*) FROM sessions WHERE length(digest) = 32", [], |row| {
            row.get(0)
        })
        .expect("hashed identifiers");
    assert_eq!(count, 2, "both digest rows persisted");
    let expected = Sha256::digest(token.expose_for_authorization().as_bytes());
    let matches: i64 = db
        .query_row(
            "SELECT count(*) FROM sessions WHERE digest = ?1",
            [expected.as_slice()],
            |row| row.get(0),
        )
        .expect("lookup by digest");
    assert_eq!(matches, 1, "each digest selects one session");
    drop(db);
    let store = SqliteSessions::open_with_clock(&path, || at(101))
        .await
        .expect("reopen");
    let presented = SessionToken::from_authorization(token.expose_for_authorization()).expect("logout after restart");
    assert!(store.revoke(&presented).await.expect("revoke"), "existing session");
    assert!(
        SessionToken::from_authorization(&"!".repeat(43)).is_none(),
        "reject malformed handle"
    );
    assert!(!store.revoke(&token).await.expect("repeat"), "idempotent revocation");
    assert!(store.revoke(&other).await.expect("other"), "independent session");
}

#[tokio::test]
async fn expiry_cannot_exceed_the_credential_lifetime() {
    let dir = tempdir().expect("temporary directory");
    let now = Arc::new(AtomicU64::new(100));
    let clock = Arc::clone(&now);
    let store =
        SqliteSessions::open_with_clock(dir.path().join("sessions.db"), move || at(clock.load(Ordering::SeqCst)))
            .await
            .expect("open");
    assert!(
        matches!(store.issue(&principal(), at(100)).await, Err(SessionError::Expired)),
        "expiry is exclusive"
    );
    assert!(
        matches!(
            store.issue(&Principal::anonymous(), at(101)).await,
            Err(SessionError::Invalid)
        ),
        "anonymous session"
    );
    let secondary = ingest(br#"{"iss":"directory","sub":"second","exp":300}"#);
    let combined = principal().with_identity(secondary.primary().clone());
    let _combined = store.issue(&combined, at(600)).await.expect("earliest expiry");
    let _token = store.issue(&principal(), at(600)).await.expect("session capped at exp");
    now.store(300, Ordering::SeqCst);
    assert_eq!(
        store.purge_expired().await.expect("purge"),
        1,
        "secondary credential expiry"
    );
    now.store(499, Ordering::SeqCst);
    assert_eq!(
        store.purge_expired().await.expect("purge"),
        0,
        "primary credential remains valid"
    );
    now.store(500, Ordering::SeqCst);
    assert_eq!(
        store.purge_expired().await.expect("purge"),
        1,
        "primary credential expiry"
    );
}
