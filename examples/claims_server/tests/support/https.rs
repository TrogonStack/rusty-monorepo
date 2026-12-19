use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use http::HeaderMap;
use hyper::server::conn::http1;
use hyper_util::rt::TokioIo;
use hyper_util::service::TowerToHyperService;
use reqwest::{Client, Response};
use tokio::net::TcpListener;
use tokio::time::timeout;
use tokio_rustls::rustls::crypto::aws_lc_rs;
use tokio_rustls::rustls::pki_types::PrivatePkcs8KeyDer;
use tokio_rustls::rustls::ServerConfig;
use tokio_rustls::TlsAcceptor;

use super::TestError;

pub(super) struct Endpoint {
    pub(super) url: String,
    listener: TcpListener,
    router: Router,
    acceptor: TlsAcceptor,
    client: Client,
}

impl Endpoint {
    pub(super) fn new(listener: TcpListener, router: Router, path: &str) -> Result<Self, TestError> {
        let address = listener.local_addr()?;
        assert!(address.ip().is_loopback(), "use a loopback HTTPS endpoint");
        let tls = rcgen::generate_simple_self_signed(vec![address.ip().to_string()])?;
        let config = ServerConfig::builder_with_provider(Arc::new(aws_lc_rs::default_provider()))
            .with_safe_default_protocol_versions()?
            .with_no_client_auth()
            .with_single_cert(
                vec![tls.cert.der().clone()],
                PrivatePkcs8KeyDer::from(tls.signing_key.serialize_der()).into(),
            )?;
        let client = Client::builder()
            .no_proxy()
            .https_only(true)
            .http1_only()
            .redirect(reqwest::redirect::Policy::none())
            .tls_certs_only([reqwest::Certificate::from_der(tls.cert.der())?])
            .build()?;
        Ok(Self {
            url: format!("https://{address}{path}"),
            listener,
            router,
            acceptor: TlsAcceptor::from(Arc::new(config)),
            client,
        })
    }

    pub(super) async fn post(&self, headers: HeaderMap) -> Result<Response, TestError> {
        // Each request uses a new TLS connection but the same router and replay cache.
        let serve = async {
            let (socket, _) = self.listener.accept().await?;
            let stream = self.acceptor.accept(socket).await?;
            http1::Builder::new()
                .keep_alive(false)
                .serve_connection(TokioIo::new(stream), TowerToHyperService::new(self.router.clone()))
                .await?;
            Ok::<_, TestError>(())
        };
        let send = self.client.post(&self.url).headers(headers).send();
        let (served, response) = timeout(Duration::from_secs(10), async { tokio::join!(serve, send) }).await?;
        served?;
        Ok(response?)
    }
}
