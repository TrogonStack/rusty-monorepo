//! Ephemeral CA and mutually authenticated peers for the loopback test.

use std::sync::Arc;
use std::time::Duration;

use rcgen::{BasicConstraints, Certificate, CertificateParams, ExtendedKeyUsagePurpose, IsCa, Issuer, KeyPair};
use reqwest::Client;
use tokio_rustls::rustls::crypto::aws_lc_rs;
use tokio_rustls::rustls::pki_types::PrivatePkcs8KeyDer;
use tokio_rustls::rustls::server::WebPkiClientVerifier;
use tokio_rustls::rustls::{RootCertStore, ServerConfig};
use tokio_rustls::TlsAcceptor;
use trogon_claims_session::certificate_thumbprint;

pub struct Peers {
    pub acceptor: TlsAcceptor,
    pub owner: Client,
    pub other: Client,
    pub anonymous: Client,
    pub thumbprint: String,
}

fn leaf(issuer: &Issuer<'_, KeyPair>, usage: ExtendedKeyUsagePurpose) -> (Certificate, KeyPair) {
    let mut params = CertificateParams::new(vec!["127.0.0.1".into()]).expect("loopback IP");
    params.extended_key_usages.push(usage);
    let key = KeyPair::generate().expect("leaf key");
    let cert = params.signed_by(&key, issuer).expect("leaf certificate");
    (cert, key)
}

fn client(root: &Certificate, identity: Option<(Certificate, KeyPair)>) -> Client {
    let mut builder = Client::builder()
        .no_proxy()
        .http1_only()
        .pool_max_idle_per_host(0)
        .timeout(Duration::from_secs(5))
        .tls_certs_only([reqwest::Certificate::from_der(root.der()).expect("test CA")]);
    if let Some((cert, key)) = identity {
        let mut pem = cert.pem();
        pem.push_str(&key.serialize_pem());
        builder = builder.identity(reqwest::Identity::from_pem(pem.as_bytes()).expect("client identity"));
    }
    builder.build().expect("client")
}

pub fn peers() -> Peers {
    let mut ca = CertificateParams::default();
    ca.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    let key = KeyPair::generate().expect("CA key");
    let root = ca.self_signed(&key).expect("CA");
    let issuer = Issuer::new(ca, key);
    let (server, key) = leaf(&issuer, ExtendedKeyUsagePurpose::ServerAuth);
    let mut roots = RootCertStore::empty();
    roots.add(root.der().clone()).expect("trusted test CA");
    let provider = Arc::new(aws_lc_rs::default_provider());
    let verifier = WebPkiClientVerifier::builder_with_provider(Arc::new(roots), Arc::clone(&provider))
        .build()
        .expect("mandatory client authentication");
    let mut config = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .expect("TLS versions")
        .with_client_cert_verifier(verifier)
        .with_single_cert(
            vec![server.der().clone()],
            PrivatePkcs8KeyDer::from(key.serialize_der()).into(),
        )
        .expect("TLS server");
    config.send_tls13_tickets = 0;
    let owner = leaf(&issuer, ExtendedKeyUsagePurpose::ClientAuth);
    let thumbprint = certificate_thumbprint(owner.0.der());
    Peers {
        acceptor: TlsAcceptor::from(Arc::new(config)),
        owner: client(&root, Some(owner)),
        other: client(&root, Some(leaf(&issuer, ExtendedKeyUsagePurpose::ClientAuth))),
        anonymous: client(&root, None),
        thumbprint,
    }
}
