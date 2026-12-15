use std::sync::{Arc, Mutex};
use std::time::Duration;

use buffa_types::google::protobuf::StringValue;
use claims_server_example::proto::example::v1::DocumentServiceClient;
use connectrpc::client::{CallOptions, ClientConfig, HttpClient};
use connectrpc::ErrorCode;
use http::header::AUTHORIZATION;
use http::HeaderValue;
use tokio::net::TcpListener;
use trogon_claims::ingest::jwt_payload;

use super::{Documents, Revision};
use crate::document_client::Observations;
use crate::{issuer, routes, DemoError};

#[tokio::test]
async fn expiry_ends_the_watch_before_the_next_revision() -> Result<(), DemoError> {
    check_watch(Change::Expires).await
}

#[tokio::test]
async fn revoked_reader_cannot_receive_the_changed_revision() -> Result<(), DemoError> {
    check_watch(Change::Revoked).await
}

#[tokio::test]
async fn an_idle_watch_ends_when_its_remaining_lifetime_elapses() -> Result<(), DemoError> {
    check_watch(Change::Idle).await
}

enum Change {
    Expires,
    Revoked,
    Idle,
}

async fn check_watch(change: Change) -> Result<(), DemoError> {
    let demo = issuer::issue()?;
    let token = demo.credentials.accepted;
    let (payload, _) = jwt_payload(&token)?;
    let expiry = Duration::from_secs(payload.get_named("exp").expect("fixture expiry").as_str().parse()?);
    let remaining = match change {
        Change::Idle => Duration::from_nanos(1),
        Change::Revoked | Change::Expires => Duration::from_secs(60),
    };
    let clock = Arc::new(Mutex::new(expiry - remaining));
    let (mut documents, updates) = Documents::new();
    let now = Arc::clone(&clock);
    documents.now = Arc::new(move || Some(*now.lock().expect("test clock")));
    let router = routes(demo.verifier, Arc::new(Observations::default()), documents);
    let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
    let config = ClientConfig::new(format!("http://{}", listener.local_addr()?).parse()?)
        .proto()
        .with_default_timeout(Duration::from_secs(5));
    let rpc = DocumentServiceClient::new(HttpClient::plaintext(), config);
    let server = axum::serve(listener, router);
    let client = async {
        for private in [false, true] {
            *clock.lock().expect("test clock") = expiry - remaining;
            updates.send_replace(Revision {
                body: "budget v1",
                readers: &["reader"],
            });
            let mut value = HeaderValue::from_str(&format!("Bearer {token}"))?;
            value.set_sensitive(true);
            let opts = CallOptions::default().with_header(AUTHORIZATION, value);
            let mut stream = if private {
                rpc.private_watch_document_with_options("budget".into(), opts).await?
            } else {
                rpc.watch_document_with_options("budget".into(), opts).await?
            };
            let first = stream.message::<StringValue>().await?.expect("initial revision");
            assert_eq!(first.view().value, "budget v1");
            if matches!(change, Change::Idle) {
                let end = stream.message::<StringValue>().await;
                assert!(matches!(end, Err(error) if error.code == ErrorCode::Unauthenticated));
                continue;
            }

            updates.send_replace(Revision {
                body: "budget v2",
                readers: &["reader"],
            });
            let second = stream.message::<StringValue>().await?.expect("permitted revision");
            assert_eq!(second.view().value, "budget v2");

            let expected = if matches!(change, Change::Expires) {
                *clock.lock().expect("test clock") = expiry;
                updates.send_modify(|revision| revision.body = "budget v3");
                ErrorCode::Unauthenticated
            } else {
                updates.send_replace(Revision {
                    body: "budget v3",
                    readers: &["editor"],
                });
                ErrorCode::PermissionDenied
            };
            let end = stream.message::<StringValue>().await;
            assert!(
                matches!(end, Err(ref error) if error.code == expected),
                "expected terminal {expected:?}"
            );
        }
        Ok(())
    };
    tokio::select! {
        result = tokio::time::timeout(Duration::from_secs(10), client) => result?,
        _ = std::future::IntoFuture::into_future(server) => Err("server stopped early".into()),
    }
}
