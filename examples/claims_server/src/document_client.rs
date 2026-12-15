//! Live checks for a shared authorization decision on HTTP and binary Connect.

use std::io::{self, Write};
use std::net::SocketAddr;
use std::sync::Mutex;
use std::time::Duration;

use buffa_types::google::protobuf::StringValue;
use claims_server_example::proto::example::v1::DocumentServiceClient;
use connectrpc::client::{CallOptions, ClientConfig, HttpClient};
use connectrpc::{ConnectError, ErrorCode};
use http::header::{AUTHORIZATION, CACHE_CONTROL, WWW_AUTHENTICATE};
use http::{HeaderMap, HeaderValue, StatusCode};
use reqwest::Client;
use tokio::sync::watch;
use trogon_claims_middleware::ConcealmentReason;

use crate::documents::Revision;
use crate::issuer::Credentials;
use crate::DemoError;

#[derive(Default)]
pub struct Observations(Mutex<Vec<ConcealmentReason>>);

impl Observations {
    pub fn record(&self, reason: ConcealmentReason) {
        self.0.lock().expect("observation log").push(reason);
    }

    fn check(&self, expected: Option<ConcealmentReason>) -> Result<(), DemoError> {
        let events = std::mem::take(&mut *self.0.lock().expect("observation log"));
        if events != expected.as_slice() {
            return Err(format!("expected local concealment {expected:?}, got {events:?}").into());
        }
        Ok(())
    }
}

fn options(token: Option<&str>) -> Result<CallOptions, DemoError> {
    let mut options = CallOptions::default();
    if let Some(token) = token {
        let mut value = HeaderValue::from_str(&format!("Bearer {token}"))?;
        value.set_sensitive(true);
        options = options.with_header(AUTHORIZATION, value);
    }
    Ok(options)
}

fn check_concealed(headers: &HeaderMap) -> Result<(), DemoError> {
    if headers.contains_key(WWW_AUTHENTICATE) || headers.get(CACHE_CONTROL).is_none_or(|value| value != "no-store") {
        return Err("expected a non-cacheable document rejection without a challenge".into());
    }
    Ok(())
}

async fn check_stream(
    client: &DocumentServiceClient<HttpClient>,
    private: bool,
    id: &str,
    opts: CallOptions,
    expected: Option<ErrorCode>,
) -> Result<(), DemoError> {
    let mut stream = if private {
        client.private_watch_document_with_options(id.into(), opts).await
    } else {
        client.watch_document_with_options(id.into(), opts).await
    }?;
    let concealed = private && expected == Some(ErrorCode::NotFound);
    let first = stream.message::<StringValue>().await;
    if let Some(code) = expected {
        return match first {
            Err(error) => check_rpc_failure(error, code, concealed),
            Ok(_) => Err("expected stream rejection before the first document".into()),
        };
    }
    let first = first?.ok_or("missing initial revision")?;
    if first.view().value != "budget v1" {
        return Err("unexpected initial revision".into());
    }
    if id == "interrupted" {
        let end = stream.message::<StringValue>().await;
        if !matches!(end, Err(ref error) if error.code == ErrorCode::Unavailable
            && error.message.as_deref() == Some("subscription closed"))
        {
            return Err("expected an unavailable terminal error after the first revision".into());
        }
    }
    Ok(())
}

fn check_rpc_failure(error: ConnectError, expected: ErrorCode, concealed: bool) -> Result<(), DemoError> {
    if error.code != expected {
        return Err(format!("expected {expected:?}, got {:?}", error.code).into());
    }
    if concealed {
        check_concealed(error.response_headers())?;
        if error.message.as_deref() != Some("not found") || !error.details.is_empty() || !error.trailers().is_empty() {
            return Err("concealed RPC rejection returned resource details".into());
        }
    }
    Ok(())
}

async fn change_grants(
    rpc: &DocumentServiceClient<HttpClient>,
    tokens: &Credentials,
    updates: watch::Sender<Revision>,
) -> Result<(), DemoError> {
    let mut reader = rpc
        .watch_document_with_options("budget".into(), options(Some(&tokens.accepted))?)
        .await?;
    let mut editor = rpc
        .private_watch_document_with_options("budget".into(), options(Some(&tokens.collaborator))?)
        .await?;
    for stream in [&mut reader, &mut editor] {
        let first = stream
            .message::<StringValue>()
            .await?
            .ok_or("expected initial revision")?;
        if first.view().value != "budget v1" {
            return Err("expected both callers to see the initial revision".into());
        }
    }
    updates.send_replace(Revision {
        body: "budget v2",
        readers: &["editor"],
    });
    drop(updates);
    if !matches!(reader.message::<StringValue>().await, Err(error) if error.code == ErrorCode::PermissionDenied) {
        return Err("expected the revoked reader's stream to end with permission_denied".into());
    }
    let changed = editor
        .message::<StringValue>()
        .await?
        .ok_or("expected another revision")?;
    if changed.view().value != "budget v2" || editor.message::<StringValue>().await?.is_some() {
        return Err("expected the editor to see the new revision followed by a clean end".into());
    }
    writeln!(
        io::stdout(),
        "WatchDocument after access changed: reader permission_denied, editor budget v2"
    )?;
    Ok(())
}

pub async fn exercise(
    address: SocketAddr,
    tokens: &Credentials,
    observations: &Observations,
    updates: watch::Sender<Revision>,
) -> Result<(), DemoError> {
    let timeout = Duration::from_secs(5);
    let http = Client::builder().no_proxy().timeout(timeout).build()?;
    let config = ClientConfig::new(format!("http://{address}").parse()?)
        .proto()
        .with_default_timeout(timeout);
    let rpc = DocumentServiceClient::new(HttpClient::plaintext(), config);
    let owner = Some(tokens.accepted.as_str());
    let fallback = http
        .get(format!("http://{address}/private/documents/no/such/route"))
        .bearer_auth(&tokens.accepted)
        .send()
        .await?;
    check_concealed(fallback.headers())?;
    if fallback.status() != StatusCode::NOT_FOUND || !fallback.bytes().await?.is_empty() {
        return Err("private document fallback did not match a concealed response".into());
    }
    observations.check(Some(ConcealmentReason::NotFound))?;
    for private in [false, true] {
        let prefix = if private { "/private" } else { "" };
        for (case, token, id, decision) in [
            ("anonymous", None, "budget", Some(ErrorCode::Unauthenticated)),
            (
                "wrong audience",
                Some(tokens.wrong_audience.as_str()),
                "budget",
                Some(ErrorCode::Unauthenticated),
            ),
            ("owner", owner, "budget", None),
            ("collaborator", Some(tokens.collaborator.as_str()), "budget", None),
            (
                "unrelated member",
                Some(tokens.outsider.as_str()),
                "budget",
                Some(ErrorCode::PermissionDenied),
            ),
            (
                "other tenant",
                Some(tokens.other_tenant.as_str()),
                "budget",
                Some(ErrorCode::PermissionDenied),
            ),
            ("absent", owner, "absent", Some(ErrorCode::NotFound)),
            ("outage", owner, "unavailable", Some(ErrorCode::Unavailable)),
            ("late outage", owner, "interrupted", None),
        ] {
            let reason = match decision {
                Some(ErrorCode::Unauthenticated) if token.is_some() => Some(ConcealmentReason::Invalid),
                Some(ErrorCode::Unauthenticated) => Some(ConcealmentReason::Missing),
                Some(ErrorCode::PermissionDenied) => Some(ConcealmentReason::Forbidden),
                Some(ErrorCode::NotFound) => Some(ConcealmentReason::NotFound),
                _ => None,
            }
            .filter(|_| private);
            let concealed = reason.is_some();
            let expected = if concealed { Some(ErrorCode::NotFound) } else { decision };
            let status = expected.as_ref().map_or(StatusCode::OK, ErrorCode::http_status);
            let mut request = http.get(format!("http://{address}{prefix}/documents/{id}"));
            if let Some(value) = token {
                request = request.bearer_auth(value);
            }
            let response = request.send().await?;
            if response.status() != status {
                return Err(format!("HTTP document [{case}] expected {status}, got {}", response.status()).into());
            }
            if concealed {
                check_concealed(response.headers())?;
                if !response.bytes().await?.is_empty() {
                    return Err("concealed HTTP response included a body".into());
                }
            } else if status == StatusCode::OK && response.text().await? != "budget v1" {
                return Err("unexpected HTTP document".into());
            }
            observations.check(reason)?;

            let result = if private {
                rpc.private_get_document_with_options(id.into(), options(token)?).await
            } else {
                rpc.get_document_with_options(id.into(), options(token)?).await
            };
            match (result, expected) {
                (Err(error), Some(code)) => check_rpc_failure(error, code, concealed)?,
                (Ok(response), None) if response.view().value == "budget v1" => {}
                _ => return Err(format!("unexpected unary document result [{case}]").into()),
            }
            observations.check(reason)?;
            check_stream(&rpc, private, id, options(token)?, expected).await?;
            observations.check(reason)?;
            let unary = expected.as_ref().map_or("ok", ErrorCode::as_str);
            let stream = if id == "interrupted" {
                "budget v1 then unavailable"
            } else {
                unary
            };
            writeln!(
                io::stdout(),
                "{prefix}/documents/{id} [{case}] HTTP {status}, unary {unary}, stream {stream}"
            )?;
        }
    }
    change_grants(&rpc, tokens, updates).await
}
