//! Run HTTP and Connect clients against one short-lived Tokio listener.

mod document_client;
mod documents;
mod issuer;

use std::io::{self, Write};
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::middleware::from_fn_with_state;
use axum::routing::get;
use axum::Router;
use buffa_types::google::protobuf::StringValue;
use claims_server_example::proto::example::v1::{IdentityService, IDENTITY_SERVICE_PRIVATE_WHO_AM_I_SPEC};
use connectrpc::{Encodable, RequestContext, Response, ServiceRequest, ServiceResult};
use reqwest::header::{CACHE_CONTROL, WWW_AUTHENTICATE};
use reqwest::{Client, StatusCode};
use serde::Deserialize;
use tokio::net::TcpListener;
use tokio::sync::oneshot;
use trogon_claims::{AuthenticatedPrincipal, DynamicClaims, RoleName};
use trogon_claims_middleware::axum::require_bearer;
use trogon_claims_middleware::connectrpc::authenticated;
use trogon_claims_middleware::{BearerAuth, RejectionPolicy};

use crate::document_client::Observations;

type DemoError = Box<dyn std::error::Error + Send + Sync>;

fn describe(caller: AuthenticatedPrincipal) -> String {
    let member = RoleName::try_new("member").expect("fixed role name");
    format!(
        "subject={} member={}",
        caller.key().sub().as_str(),
        caller.primary().is_in_role(&member)
    )
}

struct Identity;

impl IdentityService for Identity {
    async fn who_am_i<'a>(
        &'a self,
        ctx: RequestContext,
        _request: ServiceRequest<'_, buffa_types::Empty>,
    ) -> ServiceResult<impl Encodable<StringValue> + Send + use<'a>> {
        let caller = authenticated::<DynamicClaims>(&ctx)?;
        Response::ok(StringValue::from(describe(caller)))
    }

    async fn private_who_am_i<'a>(
        &'a self,
        ctx: RequestContext,
        request: ServiceRequest<'_, buffa_types::Empty>,
    ) -> ServiceResult<impl Encodable<StringValue> + Send + use<'a>> {
        self.who_am_i(ctx, request).await
    }
}

async fn me(caller: AuthenticatedPrincipal) -> String {
    describe(caller)
}

fn routes(verifier: issuer::Verifier, observations: Arc<Observations>, documents: documents::Documents) -> Router {
    let auth = BearerAuth::new(verifier).with_concealment_observer(move |reason| observations.record(reason));
    let private = auth.clone().with_rejection_policy(RejectionPolicy::Conceal);
    let rpc_auth = auth
        .clone()
        .with_method_rejection_policy(IDENTITY_SERVICE_PRIVATE_WHO_AM_I_SPEC, RejectionPolicy::Conceal);
    let rpc = connectrpc::Router::new()
        .add_service(Arc::new(Identity))
        .add_service(Arc::new(documents.clone()))
        .into_axum_service()
        .with_interceptor(documents::rpc_policy(rpc_auth));

    documents::routes(auth.clone(), private.clone(), documents)
        .route(
            "/me",
            get(me).layer(from_fn_with_state(auth, require_bearer::<issuer::Verifier>)),
        )
        .route(
            "/private",
            get(me).layer(from_fn_with_state(private, require_bearer::<issuer::Verifier>)),
        )
        .fallback_service(rpc)
}

#[derive(Deserialize)]
struct RpcError {
    code: String,
}

async fn exercise(address: SocketAddr, accepted: &str, wrong_audience: &str) -> Result<(), DemoError> {
    let client = Client::builder().no_proxy().timeout(Duration::from_secs(5)).build()?;
    for (path, rpc, concealed) in [
        ("/me", false, false),
        ("/example.v1.IdentityService/WhoAmI", true, false),
        ("/example.v1.IdentityService/PrivateWhoAmI", true, true),
        ("/private", false, true),
    ] {
        let url = format!("http://{address}{path}");
        for (case, token, challenge) in [
            ("missing", None, Some("Bearer")),
            (
                "wrong audience",
                Some(wrong_audience),
                Some("Bearer error=\"invalid_token\""),
            ),
            ("valid", Some(accepted), None),
        ] {
            let mut request = if rpc {
                client
                    .post(&url)
                    .header("Connect-Protocol-Version", "1")
                    .header("Content-Type", "application/json")
                    .body("{}")
            } else {
                client.get(&url)
            };
            if let Some(value) = token {
                request = request.bearer_auth(value);
            }
            let response = request.send().await?;
            let status = response.status();
            let result = if concealed && challenge.is_some() {
                if status != StatusCode::NOT_FOUND
                    || response.headers().contains_key(WWW_AUTHENTICATE)
                    || response.headers().get(CACHE_CONTROL).is_none_or(|h| h != "no-store")
                {
                    return Err(format!(
                        "{path} [{case}] expected a non-cacheable 404 without a challenge, got {status}"
                    )
                    .into());
                }
                if rpc {
                    if response.json::<RpcError>().await?.code != "not_found" {
                        return Err("expected a Connect not_found error".into());
                    }
                } else if !response.bytes().await?.is_empty() {
                    return Err("expected an empty HTTP 404".into());
                }
                String::from("not_found")
            } else if let Some(expected) = challenge {
                if status != StatusCode::UNAUTHORIZED
                    || response.headers().get(WWW_AUTHENTICATE).is_none_or(|h| h != expected)
                {
                    return Err("expected a bearer challenge".into());
                }
                if rpc && response.json::<RpcError>().await?.code != "unauthenticated" {
                    return Err("expected a Connect unauthenticated error".into());
                }
                String::from("unauthenticated")
            } else {
                let caller = if rpc {
                    response.json::<String>().await?
                } else {
                    response.text().await?
                };
                if status != StatusCode::OK || caller != "subject=reader member=true" {
                    return Err("expected the verified caller".into());
                }
                caller
            };
            writeln!(io::stdout(), "{path} [{case}] {status} {result}")?;
        }
    }
    Ok(())
}

#[tokio::main]
async fn main() -> Result<(), DemoError> {
    let demo = issuer::issue()?;
    let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
    let address = listener.local_addr()?;
    let (shutdown, stopped) = oneshot::channel();
    let observations = Arc::new(Observations::default());
    let (documents, updates) = documents::Documents::new();
    let server = axum::serve(listener, routes(demo.verifier, Arc::clone(&observations), documents))
        .with_graceful_shutdown(async move {
            let _ = stopped.await;
        });
    let client = async {
        let result = async {
            document_client::exercise(address, &demo.credentials, &observations, updates).await?;
            exercise(address, &demo.credentials.accepted, &demo.credentials.wrong_audience).await
        }
        .await;
        let _ = shutdown.send(());
        result
    };
    let (served, checked) = tokio::join!(async { server.await }, client);
    served?;
    checked
}
