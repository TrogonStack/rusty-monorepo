# Approve a document over HTTP or ConnectRPC

Alice can approve a document herself or let a service act on her behalf.
Both requests go through the same authorization code. The approval and a
CloudEvent identifying who acted commit in one PostgreSQL transaction.

## Run the example

From the workspace root, with Docker running and OpenSSL on your path, run

```sh
mise run claims:approval
```

The [runner](../../.config/mise/tasks/claims/approval) enables the
`approval` feature and starts disposable PostgreSQL and SpiceDB containers
on loopback. The [end-to-end test](tests/approval.rs) starts an HTTPS key
server and a Tokio listener, sends signed requests through both transports,
and prints the committed direct, single-hop and chained approvals. It shuts
down after the checks.

To run one part, pass its name after `--`.

| Command | What it exercises |
| --- | --- |
| `mise run claims:approval -- approval` | Direct, delegated and private requests through both clients |
| `mise run claims:approval -- spice` | Grants, denials, revisions and caveats in SpiceDB |
| `mise run claims:approval -- outbox` | Atomic writes, competing approvals, rollback and delivery retries |

For a smaller example without Docker, see the [identity and document server](../../crates/trogon_claims_middleware/README.md#run-the-example).

## Configure the middleware

Build the verifier, SpiceDB channel and database pool once at startup. This
fragment assumes the service supplies the URLs and service credential from
trusted configuration and has already applied the [schema](src/approval/schema.sql).
The test uses an ephemeral certificate and installs its root on the verifier.

```rust
use std::time::Duration;
use claims_server_example::approval::routes;
use sqlx::PgPool;
use trogon_claims_jwt::{JwksConfig, JwksVerifier, SigningAlgorithm};
use trogon_claims_middleware::BearerAuth;
use trogon_claims_spicedb::SpiceDb;

let verifier = JwksVerifier::builder(JwksConfig {
    issuer: "https://issuer.example",
    audience: "documents",
    jwks_url,
    signing_algorithm: SigningAlgorithm::Es256,
})
.build()?;
let auth = BearerAuth::new(verifier);
let permissions = SpiceDb::connect(spicedb_url, service_credential, Duration::from_secs(5)).await?;
let pool = PgPool::connect(database_url).await?;
let router = routes(auth, permissions, pool);
axum::serve(listener, router).await?;
```

The [router](src/approval/handlers.rs) installs `require_bearer` on Axum
routes and a ConnectRPC interceptor on the generated
[`ApprovalService`](identity.proto). Both share the verifier's key cache.
Pass only the document ID as the request input. The handlers derive identity
from the authenticated principal.

| HTTP POST | ConnectRPC method | Required caller |
| --- | --- | --- |
| `/documents/{id}/approve` | `Approve` | Direct user |
| `/documents/{id}/approve-on-behalf-of` | `ApproveOnBehalfOf` | Service representing a user |
| `/private/documents/{id}/approve` | `PrivateApprove` | Direct user, with concealed rejections |

For example, the Axum extractor supplies `caller: DelegatedCaller`. The
ConnectRPC handler obtains the same type from its request context.

```rust
let caller: DelegatedCaller = refined(&ctx)?;
self.approve(delegated(caller)?, request.value).await?;
Response::ok(Empty::default())
```

The private endpoints use `RejectionPolicy::Conceal` for missing credentials,
denied access and absent documents. All three return HTTP 404 or Connect
`not_found` with `Cache-Control: no-store`. An unavailable dependency still
returns 503 or `unavailable`.

## Follow a delegated approval

These are the identity fields in the test's signed access tokens. The
[issuer](../../crates/trogon_claims_jwt/tests/support/mod.rs) also supplies
the audience and expiration. A direct request identifies Alice.

```json
{"iss":"https://issuer.example","sub":"account-a"}
```

For a delegated request, the subject stays Alice. The `act` claim identifies
the service making the request.

```json
{
  "iss": "https://issuer.example",
  "sub": "account-a",
  "act": {"iss": "https://services.example", "sub": "app-1"}
}
```

The [example directory](src/approval/mod.rs) maps the issuer and subject to
`user:alice`. It resolves the service by its issuer and either `sub: app-1`
or `client_id: assistant-client`. Replace those mappings with your account
directory. A delegated request needs a recognized user and current service
with a stated issuer. A `may_act` claim alone describes eligibility and
cannot establish who is acting.

For document `via-rpc`, the [SpiceDB schema](tests/support/approval.zed)
and [relationships](tests/support/spice.rs) require two grants.

1. Check `document:via-rpc#approve@user:alice` with `FullyConsistent`.
1. Check `user:alice#act_as@service:assistant` with
   `AtExactSnapshot(grant.checked_at().clone())` from the first check.

Only `HasPermission` passes. A direct request needs just the first check.
Both delegated grants must hold at one SpiceDB revision. This snapshot
does not extend into PostgreSQL. A relationship can change between the
permission check and the database commit.

## Follow a chain of services

Alice asks the assistant to start a workflow. The workflow calls
`POST /documents/chain-http/approve-on-behalf-of`. In the signed token,
the outermost `act` identifies the workflow. The assistant is one level deeper.

```json
{
  "iss": "https://issuer.example",
  "sub": "account-a",
  "act": {
    "iss": "https://services.example",
    "sub": "app-3",
    "act": {"iss": "https://services.example", "sub": "app-1"}
  }
}
```

The handler checks Alice's `approve` permission and the workflow's
`act_as` permission for Alice at the same revision. The issuer supplies the
chain. This service verifies the token and consumes the chain.

Following [RFC 8693 §4.1](https://www.rfc-editor.org/rfc/rfc8693.html#section-4.1),
`current_actor().prior_actors()` lists previous actors newest first for
auditing. Their permissions have no effect on the decision. The ConnectRPC
example succeeds with an ungranted service in the history. Moving that
service to the current position yields `permission_denied` even when a
previous actor has a grant.

The verifier accepts up to ten actors, including the current service.
An eleventh fails authentication before the handler runs.

## Inspect and deliver the event

The [transaction](src/approval/outbox.rs) locks the document, rejects
self-approval by the represented user and requires a pending document.
It updates the status and inserts a structured CloudEvent into the outbox.
An insert failure rolls back the approval. Concurrent requests produce one
successful transition and one event.

The v2 event keeps `sub` and nested `act` in the same order as the token.
It uses local IDs for recognized identities, including services resolved
from `client_id`. A direct approval has only `{"sub":"alice"}` in
`data.actor`. The chained HTTP request produces the following event with
a fresh ID on each run.

```json
{
  "specversion": "1.0",
  "id": "f3f9c350-a9bf-4929-a6f1-541265b7a09a",
  "source": "urn:example:documents",
  "type": "example.document.approved.v2",
  "subject": "document:chain-http",
  "datacontenttype": "application/json",
  "data": {
    "document_id": "chain-http",
    "actor": {
      "sub": "alice",
      "act": {
        "sub": "workflow",
        "act": {"sub": "assistant"}
      }
    }
  }
}
```

If a historical actor has no directory mapping, the example preserves its
position with an `unmapped:` prefix and a SHA-256 digest of the key type,
issuer and identifier. These stable IDs can be correlated across events.
Treat them as sensitive, especially when source identifiers are easy to
guess. The event omits bearer tokens, roles, scopes and raw issuer claims.

`outbox::deliver_one` locks a pending row with `FOR UPDATE SKIP LOCKED`.
The demo acknowledges a successful write to stdout. In a worker, wait for
the broker's acknowledgement inside the callback. An error or a five-second
timeout leaves the event pending. A crash after acknowledgement and before
commit can repeat delivery. Deduplicate by `(source, id)` at the consumer.
