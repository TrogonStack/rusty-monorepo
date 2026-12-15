//! Certificate-bound sessions backed by a trusted SQLite database.
//!
//! The application must control the database directory and protect its contents,
//! including journal files and backups. Session handles are hashed, but the
//! principal snapshots contain plaintext claims. Use a Tokio runtime.

mod verifier;

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use rusqlite::{params, Connection, OptionalExtension};
use sha2::{Digest, Sha256};
use thiserror::Error;
use tokio::sync::Mutex;
use tokio::task::spawn_blocking;
use trogon_claims::{Binding, BindingMethod, Principal};
use zeroize::Zeroizing;

pub use verifier::{certificate_thumbprint, SessionVerifier};

/// A random session handle. Only its digest is used for storage and lookup.
pub struct SessionToken(Zeroizing<String>);

impl SessionToken {
    /// Parse a handle for revocation after a restart. Parsing alone neither
    /// authenticates the request nor verifies the client's certificate.
    pub fn from_authorization(presented: &str) -> Option<Self> {
        let mut bytes = Zeroizing::new([0_u8; 32]);
        if presented.len() == 43 && URL_SAFE_NO_PAD.decode_slice(presented, bytes.as_mut()).ok() == Some(32) {
            Some(Self(Zeroizing::new(presented.to_owned())))
        } else {
            None
        }
    }

    /// Use only when delivering the credential to the client over TLS.
    pub fn expose_for_authorization(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Error)]
#[non_exhaustive]
pub enum SessionError {
    #[error("an authenticated, certificate-bound primary is required")]
    Invalid,
    #[error("the session or a source credential has expired")]
    Expired,
    #[error("the session clock is outside the supported range")]
    Clock,
    #[error("invalid credential lifetime")]
    Lifetime(#[from] trogon_claims::ClaimLookupError),
    #[error("could not encode the principal")]
    Snapshot(#[from] serde_json::Error),
    #[error("session storage failed")]
    Storage(#[from] rusqlite::Error),
    #[error("session worker failed")]
    Worker(#[from] tokio::task::JoinError),
    #[error("could not generate a session handle")]
    Random(#[from] getrandom::Error),
}

/// Clones share one connection. SQL runs on Tokio's blocking pool.
#[derive(Clone)]
pub struct SqliteSessions {
    database: Arc<Mutex<Connection>>,
    clock: Arc<dyn Fn() -> SystemTime + Send + Sync>,
}

fn seconds(time: SystemTime) -> Result<i64, SessionError> {
    time.duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|elapsed| i64::try_from(elapsed.as_secs()).ok())
        .ok_or(SessionError::Clock)
}

fn digest(value: &str) -> [u8; 32] {
    Sha256::digest(value.as_bytes()).into()
}

fn lifetime(principal: &Principal, until: SystemTime) -> Result<i64, SessionError> {
    let primary = principal.primary().as_authenticated().ok_or(SessionError::Invalid)?;
    let thumbprint = match primary.binding() {
        Binding::Asserted(cnf) => cnf.x5t_s256().ok_or(SessionError::Invalid)?.as_str(),
        Binding::Verified(proof) if proof.method() == BindingMethod::MutualTls => proof.thumbprint(),
        _ => return Err(SessionError::Invalid),
    };
    if thumbprint.len() != 43 || !URL_SAFE_NO_PAD.decode(thumbprint).is_ok_and(|bytes| bytes.len() == 32) {
        return Err(SessionError::Invalid);
    }
    let mut expiry = seconds(until)?;
    for identity in principal.authenticated_identities() {
        if let Some(limit) = identity.claims().standard().expires_at()? {
            expiry = expiry.min(limit.secs());
        }
    }
    Ok(expiry)
}

impl SqliteSessions {
    /// Open or create a database in an application-controlled location.
    pub async fn open(path: impl AsRef<Path>) -> Result<Self, SessionError> {
        Self::open_with_clock(path, SystemTime::now).await
    }

    /// Use a trusted clock for all lifetime checks, including restored sessions.
    pub async fn open_with_clock(
        path: impl AsRef<Path>,
        clock: impl Fn() -> SystemTime + Send + Sync + 'static,
    ) -> Result<Self, SessionError> {
        let path = path.as_ref().to_owned();
        let database = spawn_blocking(move || -> rusqlite::Result<Connection> {
            let db = Connection::open(path)?;
            db.busy_timeout(Duration::from_secs(2))?;
            db.execute_batch(
                "CREATE TABLE IF NOT EXISTS sessions (
                    digest BLOB PRIMARY KEY CHECK(length(digest) = 32),
                    expires_at INTEGER NOT NULL,
                    principal BLOB NOT NULL
                ) STRICT, WITHOUT ROWID;
                CREATE INDEX IF NOT EXISTS session_expiry ON sessions(expires_at);",
            )?;
            Ok(db)
        })
        .await??;
        Ok(Self {
            database: Arc::new(Mutex::new(database)),
            clock: Arc::new(clock),
        })
    }

    async fn run<T: Send + 'static>(
        &self,
        operation: impl FnOnce(&Connection) -> Result<T, SessionError> + Send + 'static,
    ) -> Result<T, SessionError> {
        let db = Arc::clone(&self.database).lock_owned().await;
        spawn_blocking(move || operation(&db)).await?
    }

    /// Issue after trusted authentication. Expiry is exclusive, rounded down
    /// to seconds and capped by the earliest credential expiry.
    pub async fn issue(&self, principal: &Principal, expires_at: SystemTime) -> Result<SessionToken, SessionError> {
        let expires = lifetime(principal, expires_at)?;
        let snapshot = serde_json::to_vec(principal)?;
        let mut random = Zeroizing::new([0_u8; 32]);
        getrandom::fill(random.as_mut())?;
        let token = SessionToken(Zeroizing::new(URL_SAFE_NO_PAD.encode(random.as_slice())));
        let key = digest(&token.0);
        let clock = Arc::clone(&self.clock);
        self.run(move |db| {
            if expires <= seconds(clock())? {
                return Err(SessionError::Expired);
            }
            db.execute(
                "INSERT INTO sessions (digest, expires_at, principal) VALUES (?1, ?2, ?3)",
                params![key.as_slice(), expires, snapshot],
            )?;
            Ok(token)
        })
        .await
    }

    /// Delete one session. Returns false if it was already removed.
    pub async fn revoke(&self, token: &SessionToken) -> Result<bool, SessionError> {
        let key = digest(&token.0);
        self.run(move |db| Ok(db.execute("DELETE FROM sessions WHERE digest = ?1", [key.as_slice()])? != 0))
            .await
    }

    /// Reclaim expired records. Verification never depends on this cleanup.
    pub async fn purge_expired(&self) -> Result<usize, SessionError> {
        let clock = Arc::clone(&self.clock);
        self.run(move |db| Ok(db.execute("DELETE FROM sessions WHERE expires_at <= ?1", [seconds(clock())?])?))
            .await
    }

    async fn lookup(&self, token: &str) -> Result<Option<Vec<u8>>, SessionError> {
        let key = digest(token);
        let clock = Arc::clone(&self.clock);
        self.run(move |db| {
            let row: Option<(i64, Vec<u8>)> = db
                .query_row(
                    "SELECT expires_at, principal FROM sessions WHERE digest = ?1",
                    [key.as_slice()],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()?;
            let now = seconds(clock())?;
            Ok(row.filter(|(expiry, _)| *expiry > now).map(|(_, snapshot)| snapshot))
        })
        .await
    }
}
