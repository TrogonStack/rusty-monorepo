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
and prints four committed events. It shuts down after the checks.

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
use trogon_claims_jwt::{JwksVerifier, SigningAlgorithm};
use trogon_claims_middleware::BearerAuth;
use trogon_claims_spicedb::SpiceDb;

let verifier = JwksVerifier::builder(
    "https://issuer.example", "documents", jwks_url, SigningAlgorithm::Es256,
).build()?;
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
directory. The example accepts one hop. It rejects unknown identities,
unstated actor issuers, nested actors and delegation based on `may_act` alone.

For document `via-rpc`, the [SpiceDB schema](tests/support/approval.zed)
and [relationships](tests/support/spice.rs) require two grants.

1. Check `document:via-rpc#approve@user:alice` with `FullyConsistent`.
2. Check `user:alice#act_as@service:assistant` with
   `AtExactSnapshot(grant.checked_at().clone())` from the first check.

Only `HasPermission` passes. A direct request needs just the first check.
Both delegated grants must hold at one SpiceDB revision. This snapshot
does not extend into PostgreSQL. A relationship can change between the
permission check and the database commit.

## Inspect and deliver the event

The [transaction](src/approval/outbox.rs) locks the document, rejects
self-approval by the represented user and requires a pending document.
It updates the status and inserts a structured CloudEvent into the outbox.
An insert failure rolls back the approval. Concurrent requests produce one
successful transition and one event.

For a direct approval, `data.actor` is `{"kind":"user","id":"alice"}`.
For a delegated approval, the event records the service and the user it
represented. Each run generates new event IDs.

```json
{
  "specversion": "1.0",
  "id": "f3f9c350-a9bf-4929-a6f1-541265b7a09a",
  "source": "urn:example:documents",
  "type": "example.document.approved.v1",
  "subject": "document:via-rpc",
  "datacontenttype": "application/json",
  "data": {
    "document_id": "via-rpc",
    "actor": {
      "kind": "service",
      "id": "assistant",
      "on_behalf_of": {"kind": "user", "id": "alice"}
    }
  }
}
```

`outbox::deliver_one` locks a pending row with `FOR UPDATE SKIP LOCKED`.
The demo acknowledges a successful write to stdout. In a worker, wait for
the broker's acknowledgement inside the callback. An error or a five-second
timeout leaves the event pending. A crash after acknowledgement and before
commit can repeat delivery. Deduplicate by `(source, id)` at the consumer.
