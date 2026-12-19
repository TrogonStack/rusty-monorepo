use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use http::header::AUTHORIZATION;
use http::{HeaderMap, HeaderValue};
use jsonwebtoken::jwk::Jwk;
use jsonwebtoken::{encode, Algorithm, EncodingKey, Header};
use rcgen::{generate_simple_self_signed, KeyPair, PKCS_ECDSA_P256_SHA256};
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;
use tokio_rustls::rustls::crypto::aws_lc_rs;
use tokio_rustls::rustls::pki_types::PrivatePkcs8KeyDer;
use tokio_rustls::rustls::ServerConfig;
use tokio_rustls::TlsAcceptor;
use trogon_claims::{NameClaimType, RoleClaimType, WellKnownClaim};
use trogon_claims_jwt::{JwksConfig, JwksVerifier, JwksVerifierBuilder, SigningAlgorithm};
use trogon_claims_middleware::BearerAuth;

pub fn claims() -> Value {
    json!({
        "iss": "https://issuer.example", "aud": ["documents", "other"], "sub": "reader",
        "exp": jsonwebtoken::get_current_timestamp() + 600, "roles": ["member"]
    })
}

pub fn headers(token: &str) -> HeaderMap {
    let mut headers = HeaderMap::new();
    let mut authorization = HeaderValue::from_str(&format!("Bearer {token}")).expect("valid authorization header");
    authorization.set_sensitive(true);
    headers.insert(AUTHORIZATION, authorization);
    headers
}

pub struct Issuer {
    pub header: Header,
    pub public: Jwk,
    key: EncodingKey,
}

impl Issuer {
    pub fn new(id: &str) -> Self {
        let pair = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).expect("generate EC key");
        let key = EncodingKey::from_ec_der(&pair.serialize_der());
        let mut public = Jwk::from_encoding_key(&key, Algorithm::ES256).expect("export verification key");
        let mut header = Header::new(Algorithm::ES256);
        header.typ = Some("at+jwt".into());
        header.kid = Some(id.into());
        public.common.key_id = header.kid.clone();
        Self { header, public, key }
    }

    pub fn sign(&self, payload: &Value) -> HeaderMap {
        headers(&encode(&self.header, payload, &self.key).expect("sign fixture"))
    }

    pub fn body(&self) -> String {
        json!({"keys": [self.public]}).to_string()
    }
}

pub struct Server {
    pub url: String,
    cert: Vec<u8>,
    calls: Arc<AtomicUsize>,
    response: Arc<Mutex<String>>,
    task: JoinHandle<()>,
}

fn ok(body: &str) -> String {
    format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

impl Server {
    pub async fn new(body: &str) -> Self {
        let tls = generate_simple_self_signed(vec!["127.0.0.1".to_owned()]).expect("loopback certificate");
        let config = ServerConfig::builder_with_provider(Arc::new(aws_lc_rs::default_provider()))
            .with_safe_default_protocol_versions()
            .expect("TLS versions")
            .with_no_client_auth()
            .with_single_cert(
                vec![tls.cert.der().clone()],
                PrivatePkcs8KeyDer::from(tls.signing_key.serialize_der()).into(),
            )
            .expect("TLS test server");
        let acceptor = TlsAcceptor::from(Arc::new(config));
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind key server");
        let url = format!("https://{}/keys", listener.local_addr().expect("test address"));
        let response = Arc::new(Mutex::new(ok(body)));
        let calls = Arc::new(AtomicUsize::new(0));
        let replies = Arc::clone(&response);
        let count = Arc::clone(&calls);
        let task = tokio::spawn(async move {
            loop {
                let (stream, _) = listener.accept().await.expect("test connection");
                let Ok(mut tls) = acceptor.accept(stream).await else {
                    continue;
                };
                let mut bytes = [0; 4096];
                let mut used = 0;
                while !bytes[..used].ends_with(b"\r\n\r\n") {
                    let read = tls.read(&mut bytes[used..]).await.expect("read key request");
                    assert!(read > 0, "incomplete request");
                    used += read;
                }
                assert!(bytes.starts_with(b"GET /keys HTTP/1.1"), "expected configured path");
                count.fetch_add(1, Ordering::Relaxed);
                let reply = replies.lock().expect("read reply").clone();
                if reply.is_empty() {
                    std::future::pending::<()>().await;
                }
                let _ = tls.write_all(reply.as_bytes()).await;
                let _ = tls.shutdown().await;
            }
        });
        Self {
            url,
            cert: tls.cert.der().to_vec(),
            calls,
            response,
            task,
        }
    }

    pub fn root_der(&self) -> &[u8] {
        &self.cert
    }

    pub fn calls(&self) -> usize {
        self.calls.load(Ordering::Relaxed)
    }

    pub fn respond(&self, response: String) {
        *self.response.lock().expect("set reply") = response;
    }

    pub fn rotate(&self, body: &str) {
        self.respond(ok(body));
    }

    pub fn builder(&self, signing_algorithm: SigningAlgorithm) -> JwksVerifierBuilder {
        JwksVerifier::builder(JwksConfig {
            issuer: "https://issuer.example",
            audience: "documents",
            jwks_url: &self.url,
            signing_algorithm,
            name_claim_type: NameClaimType::new(WellKnownClaim::Sub.into()),
            role_claim_type: RoleClaimType::new(WellKnownClaim::Roles.into()),
        })
        .trusted_root_der(self.root_der())
    }

    pub fn auth(&self) -> BearerAuth<JwksVerifier> {
        BearerAuth::new(self.builder(SigningAlgorithm::Es256).build().expect("valid settings"))
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.task.abort();
    }
}
