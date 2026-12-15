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
    check_watch(ErrorCode::Unauthenticated).await
}

#[tokio::test]
async fn revoked_reader_cannot_receive_the_changed_revision() -> Result<(), DemoError> {
    check_watch(ErrorCode::PermissionDenied).await
}

async fn check_watch(expected: ErrorCode) -> Result<(), DemoError> {
    let demo = issuer::issue()?;
    let token = demo.credentials.accepted;
    let (payload, _) = jwt_payload(&token)?;
    let expiry = Duration::from_secs(payload.get_named("exp").expect("fixture expiry").as_str().parse()?);
    let clock = Arc::new(Mutex::new(expiry - Duration::from_secs(60)));
    let (mut documents, updates) = Documents::new();
    let initial = documents.revisions.borrow().body;
    assert!(documents.revisions.borrow().readers.contains(&"reader"));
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
            *clock.lock().expect("test clock") = expiry - Duration::from_secs(60);
            updates.send_replace(Revision {
                body: initial,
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
            assert_eq!(first.view().value, initial);

            updates.send_replace(Revision {
                body: "budget v2",
                readers: &["reader"],
            });
            let second = stream.message::<StringValue>().await?.expect("permitted revision");
            assert_eq!(second.view().value, "budget v2");

            let readers: &[&str] = if expected == ErrorCode::Unauthenticated {
                *clock.lock().expect("test clock") = expiry;
                &["reader"]
            } else {
                &["editor"]
            };
            updates.send_replace(Revision {
                body: "budget v3",
                readers,
            });
            let end = stream.message::<StringValue>().await;
            assert!(
                matches!(end, Err(ref error) if error.code == expected),
                "expected terminal {expected:?}"
            );
        }
        Ok(())
    };
    tokio::select! {
        result = client => result,
        _ = std::future::IntoFuture::into_future(server) => Err("server stopped early".into()),
    }
}
