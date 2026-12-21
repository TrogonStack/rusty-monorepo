use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::http::header::{HeaderMap, CONTENT_TYPE};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::any;
use axum::Router;
use futures_util::StreamExt as _;
use secrecy::SecretString;
use tokio::net::TcpListener;
use tokio::sync::{oneshot, Notify};

use super::*;
use crate::commands::mcp::serve::upstream::Upstream;

const TOKEN: &str = "local-gateway-token";

/// An upstream whose stream sends one event, then holds until released.
#[cfg_attr(
    dylint_lib = "trogon_dylint_lints",
    expect(
        discarded_task_handle,
        reason = "the upstream lives as long as the test process and is never joined"
    )
)]
async fn held_stream(release: Arc<Notify>) -> std::net::SocketAddr {
    let app = Router::new().route(
        "/sse",
        any(move || {
            let release = Arc::clone(&release);
            async move {
                let stream = futures_util::stream::unfold(0u8, move |step| {
                    let release = Arc::clone(&release);
                    async move {
                        match step {
                            0 => Some((Ok::<_, std::io::Error>(b"data: first\n\n".to_vec()), 1)),
                            1 => {
                                release.notified().await;
                                Some((Ok(b"data: last\n\n".to_vec()), 2))
                            }
                            _ => None,
                        }
                    }
                });
                Response::builder()
                    .header(CONTENT_TYPE, "text/event-stream")
                    .body(Body::from_stream(stream))
                    .expect("response")
            }
        }),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move { axum::serve(listener, app).await.expect("serve") });
    addr
}

async fn until<F, Fut>(mut check: F)
where
    F: FnMut() -> Fut,
    Fut: Future<Output = bool>,
{
    for _ in 0..100 {
        if check().await {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("condition never held");
}

#[tokio::test]
async fn shutdown_keeps_answering_probes_and_waits_for_open_streams() {
    let release = Arc::new(Notify::new());
    let upstream = held_stream(Arc::clone(&release)).await;
    let url = reqwest::Url::parse(&format!("http://{upstream}/sse")).expect("url");
    let readiness = Readiness::new();
    let gateway = Arc::new(Gateway::new(
        Some(LocalToken::new(&SecretString::from(TOKEN))),
        Upstreams::resolved(
            [(
                "stream".to_owned(),
                Upstream::assembled("stream", url, HeaderMap::new(), None),
            )],
            &[],
        ),
        readiness.clone(),
    ));
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    let (stop, stopped) = oneshot::channel::<()>();
    let server = tokio::spawn(serve(listener, router(gateway), readiness, async {
        let _ = stopped.await;
    }));
    let http = reqwest::Client::new();
    let relay = || {
        http.post(format!("http://{addr}/mcp/stream"))
            .bearer_auth(TOKEN)
            .body("{}")
            .send()
    };
    let probe = |path: &'static str| {
        let http = http.clone();
        async move {
            http.get(format!("http://{addr}{path}"))
                .send()
                .await
                .expect("probe")
                .status()
        }
    };

    let open = relay().await.expect("open stream");
    let mut chunks = open.bytes_stream();
    let first = chunks.next().await.expect("first").expect("bytes");
    assert_eq!(&first[..], b"data: first\n\n");

    stop.send(()).expect("stop");

    until(|| async { probe("/-/readiness").await == StatusCode::SERVICE_UNAVAILABLE }).await;
    assert_eq!(probe("/-/liveness").await, StatusCode::OK);
    assert_eq!(
        relay().await.expect("refused").status(),
        StatusCode::SERVICE_UNAVAILABLE
    );
    assert!(!server.is_finished(), "the gateway must wait for the open stream");

    release.notify_one();
    let last = chunks.next().await.expect("last").expect("bytes");
    assert_eq!(&last[..], b"data: last\n\n");
    assert!(chunks.next().await.is_none());

    tokio::time::timeout(Duration::from_secs(2), server)
        .await
        .expect("stops once drained")
        .expect("join")
        .expect("serve");
}
