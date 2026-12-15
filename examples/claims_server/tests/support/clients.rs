use super::{jwks, TestError};
use claims_server_example::proto::example::v1::ApprovalServiceClient;
use connectrpc::client::{CallOptions, ClientConfig, HttpClient};
use connectrpc::ErrorCode;
use http::header::{AUTHORIZATION, CACHE_CONTROL, WWW_AUTHENTICATE};
use http::{HeaderMap, StatusCode};
use reqwest::Client;
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::time::Duration;

#[derive(Clone, Copy, Debug)]
pub enum Operation {
    Direct,
    Delegated,
    Private,
}

pub struct Clients {
    address: SocketAddr,
    http: Client,
    rpc: ApprovalServiceClient<HttpClient>,
}

impl Clients {
    pub fn new(address: SocketAddr) -> Result<Self, TestError> {
        let timeout = Duration::from_secs(5);
        let config = ClientConfig::new(format!("http://{address}").parse()?)
            .proto()
            .with_default_timeout(timeout);
        Ok(Self {
            address,
            http: Client::builder().no_proxy().timeout(timeout).build()?,
            rpc: ApprovalServiceClient::new(HttpClient::plaintext(), config),
        })
    }

    pub async fn http(
        &self,
        op: Operation,
        id: &str,
        headers: &HeaderMap,
        expected: StatusCode,
    ) -> Result<(), TestError> {
        let path = match op {
            Operation::Direct => format!("/documents/{id}/approve"),
            Operation::Delegated => format!("/documents/{id}/approve-on-behalf-of"),
            Operation::Private => format!("/private/documents/{id}/approve"),
        };
        let res = self
            .http
            .post(format!("http://{}{path}", self.address))
            .headers(headers.clone())
            .send()
            .await?;
        assert_eq!(res.status(), expected, "HTTP {path}");
        if matches!(op, Operation::Private) && expected == StatusCode::NOT_FOUND {
            assert_eq!(
                res.headers()[CACHE_CONTROL],
                "no-store",
                "private failure is never cacheable"
            );
            assert!(!res.headers().contains_key(WWW_AUTHENTICATE), "hide the challenge");
            assert!(res.bytes().await?.is_empty(), "hide the reason");
        }
        Ok(())
    }

    pub async fn rpc(
        &self,
        op: Operation,
        id: &str,
        headers: &HeaderMap,
        expected: Option<ErrorCode>,
    ) -> Result<(), TestError> {
        let mut options = CallOptions::default();
        if let Some(value) = headers.get(AUTHORIZATION) {
            options = options.with_header(AUTHORIZATION, value.clone());
        }
        let result = match op {
            Operation::Direct => self.rpc.approve_with_options(id.into(), options).await,
            Operation::Delegated => self.rpc.approve_on_behalf_of_with_options(id.into(), options).await,
            Operation::Private => self.rpc.private_approve_with_options(id.into(), options).await,
        };
        let error = result.err();
        assert_eq!(error.as_ref().map(|e| e.code), expected, "RPC {op:?} {id}");
        if matches!(op, Operation::Private) && expected == Some(ErrorCode::NotFound) {
            let error = error.expect("private failure");
            assert_eq!(error.message.as_deref(), Some("not found"), "generic public reason");
            assert_eq!(error.response_headers()[CACHE_CONTROL], "no-store", "no caching");
            assert!(!error.response_headers().contains_key(WWW_AUTHENTICATE), "no challenge");
        }
        Ok(())
    }

    pub async fn denied(
        &self,
        op: Operation,
        id: &str,
        headers: &HeaderMap,
        error: ErrorCode,
    ) -> Result<(), TestError> {
        self.http(op, id, headers, error.http_status()).await?;
        self.rpc(op, id, headers, Some(error)).await
    }
}

pub fn credential(issuer: &jwks::Issuer, subject: &str, actor: Option<Value>) -> HeaderMap {
    let mut claims = jwks::claims();
    claims["sub"] = json!(subject);
    if let Some(actor) = actor {
        claims["act"] = actor;
    }
    issuer.sign(&claims)
}
