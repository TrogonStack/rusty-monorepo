use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use jsonwebtoken::jwk::Jwk;
use jsonwebtoken::{encode, Algorithm, EncodingKey, Header};
use rcgen::{generate_simple_self_signed, KeyPair, RsaKeySize, PKCS_ECDSA_P256_SHA256, PKCS_RSA_SHA256};
use reqwest::{Certificate, Client};
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;
use tokio_rustls::rustls::crypto::aws_lc_rs;
use tokio_rustls::rustls::pki_types::PrivatePkcs8KeyDer;
use tokio_rustls::rustls::ServerConfig;
use tokio_rustls::server::TlsStream;
use tokio_rustls::TlsAcceptor;
use trogon_oidc::{AuthorizationAttempt, OidcClient, OidcError};

pub struct SigningKey {
    pub header: Header,
    pub public: Jwk,
    key: EncodingKey,
}

impl SigningKey {
    pub fn new(id: &str) -> Self {
        let pair = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).expect("generate key");
        Self::from_key(id, EncodingKey::from_ec_der(&pair.serialize_der()), Algorithm::ES256)
    }

    /// An RSA key whose published form does not name an algorithm, so it can
    /// verify any RSA signature.
    pub fn rsa(id: &str) -> Self {
        let pair = KeyPair::generate_rsa_for(&PKCS_RSA_SHA256, RsaKeySize::_2048).expect("generate key");
        let key = EncodingKey::from_rsa_pem(pair.serialize_pem().as_bytes()).expect("load key");
        let mut key = Self::from_key(id, key, Algorithm::RS256);
        key.public.common.key_algorithm = None;
        key
    }

    fn from_key(id: &str, key: EncodingKey, algorithm: Algorithm) -> Self {
        let mut public = Jwk::from_encoding_key(&key, algorithm).expect("export public key");
        public.common.key_id = Some(id.to_owned());
        let mut header = Header::new(algorithm);
        header.kid = Some(id.to_owned());
        Self { header, public, key }
    }

    pub fn sign(&self, claims: &Value) -> String {
        encode(&self.header, claims, &self.key).expect("sign token")
    }
}

pub fn jwks(keys: &[&SigningKey]) -> Value {
    let keys: Vec<&Jwk> = keys.iter().map(|key| &key.public).collect();
    json!({ "keys": keys })
}

#[derive(Clone)]
pub struct Request {
    pub path: String,
    pub authorization: Option<String>,
    pub body: String,
}

/// An HTTPS provider on loopback that records every request it receives.
pub struct Provider {
    pub issuer: String,
    http: Client,
    replies: Arc<Mutex<HashMap<String, (u16, String)>>>,
    requests: Arc<Mutex<Vec<Request>>>,
    task: JoinHandle<()>,
}

impl Provider {
    pub async fn new() -> Self {
        let tls = generate_simple_self_signed(vec!["127.0.0.1".to_owned()]).expect("loopback certificate");
        let config = ServerConfig::builder_with_provider(Arc::new(aws_lc_rs::default_provider()))
            .with_safe_default_protocol_versions()
            .expect("TLS versions")
            .with_no_client_auth()
            .with_single_cert(
                vec![tls.cert.der().clone()],
                PrivatePkcs8KeyDer::from(tls.signing_key.serialize_der()).into(),
            )
            .expect("TLS provider");
        let root = Certificate::from_der(tls.cert.der()).expect("root certificate");
        let http = Client::builder()
            .https_only(true)
            .no_proxy()
            .tls_certs_only([root])
            .build()
            .expect("HTTP client");
        let acceptor = TlsAcceptor::from(Arc::new(config));
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind provider");
        let issuer = format!("https://{}", listener.local_addr().expect("provider address"));
        let replies = Arc::new(Mutex::new(HashMap::new()));
        let requests = Arc::new(Mutex::new(Vec::new()));
        let task = tokio::spawn(serve(listener, acceptor, Arc::clone(&replies), Arc::clone(&requests)));
        let provider = Self {
            issuer,
            http,
            replies,
            requests,
            task,
        };
        provider.reply(
            "/.well-known/openid-configuration",
            200,
            &json!({
                "issuer": provider.issuer,
                "authorization_endpoint": format!("{}/authorize", provider.issuer),
                "token_endpoint": format!("{}/token", provider.issuer),
                "jwks_uri": format!("{}/jwks", provider.issuer),
            }),
        );
        provider
    }

    pub fn reply(&self, path: &str, status: u16, body: &Value) {
        self.replies
            .lock()
            .expect("set reply")
            .insert(path.to_owned(), (status, body.to_string()));
    }

    pub fn requests(&self, path: &str) -> Vec<Request> {
        let requests = self.requests.lock().expect("read requests");
        requests
            .iter()
            .filter(|request| request.path == path)
            .cloned()
            .collect()
    }

    /// Wait until `count` requests for `path` have arrived.
    pub async fn received(&self, path: &str, count: usize) {
        while self.requests(path).len() < count {
            tokio::task::yield_now().await;
        }
    }

    pub async fn client(&self) -> OidcClient {
        self.discover(&self.issuer).await.expect("discover provider")
    }

    pub async fn discover(&self, issuer: &str) -> Result<OidcClient, OidcError> {
        OidcClient::discover_with_client(self.http.clone(), issuer).await
    }

    pub fn claims(&self, attempt: &AuthorizationAttempt) -> Value {
        let now = jsonwebtoken::get_current_timestamp();
        json!({
            "iss": self.issuer, "sub": "user-42", "aud": "console",
            "exp": now + 600, "iat": now, "nonce": attempt.nonce()
        })
    }
}

impl Drop for Provider {
    fn drop(&mut self) {
        self.task.abort();
    }
}

pub fn attempt(client: &OidcClient) -> AuthorizationAttempt {
    client
        .authorization("console", "https://console.example/callback", &["openid"])
        .expect("authorization")
}

async fn serve(
    listener: TcpListener,
    acceptor: TlsAcceptor,
    replies: Arc<Mutex<HashMap<String, (u16, String)>>>,
    requests: Arc<Mutex<Vec<Request>>>,
) {
    loop {
        let (stream, _) = listener.accept().await.expect("provider connection");
        let Ok(mut tls) = acceptor.accept(stream).await else {
            continue;
        };
        let request = read_request(&mut tls).await;
        let (status, body) = replies
            .lock()
            .expect("read reply")
            .get(&request.path)
            .cloned()
            .unwrap_or((404, String::new()));
        requests.lock().expect("record request").push(request);
        let reply = format!(
            "HTTP/1.1 {status} Reply\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        // The client may have stopped waiting for the reply.
        let _ = tls.write_all(reply.as_bytes()).await;
        let _ = tls.shutdown().await;
    }
}

async fn read_request(tls: &mut TlsStream<TcpStream>) -> Request {
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        head.push(tls.read_u8().await.expect("read request head"));
    }
    let head = String::from_utf8(head).expect("request head");
    let header = |name: &str| {
        head.lines().find_map(|line| {
            let (key, value) = line.split_once(": ")?;
            key.eq_ignore_ascii_case(name).then(|| value.to_owned())
        })
    };
    let length = header("content-length").map_or(0, |value| value.parse().expect("content length"));
    let mut body = vec![0; length];
    tls.read_exact(&mut body).await.expect("read request body");
    Request {
        path: head.split(' ').nth(1).expect("request path").to_owned(),
        authorization: header("authorization"),
        body: String::from_utf8(body).expect("request body"),
    }
}
