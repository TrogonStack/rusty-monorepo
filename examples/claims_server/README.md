# Approve a document over HTTP or ConnectRPC

Alice can approve a document herself or let a service act on her behalf.
Both requests go through the same authorization code. The approval and a
CloudEvent identifying who acted commit in one PostgreSQL transaction.

## Run the example

For the [full approval pilot](PILOT.md), including revocation while a write
waits for a lock and recovery after a rollback, run `mise run claims:pilot`.
To run just the showcase, use Docker with Compose and OpenSSL from the
workspace root.

```sh
mise run claims:approval -- showcase
```

The [runner](../../.config/mise/tasks/claims/approval) uses disposable loopback
services and generates its own credentials. You do not need an existing issuer,
database or NATS account.

1. Watch the [document client](src/document_client.rs) open ConnectRPC streams.
   The editor gets the next revision. The reader loses access and gets
   `permission_denied`. The [stream tests](src/documents_tests.rs) also cover
   expiration during active and idle watches.
2. The [external clients](tests/live.rs) start the approval server as a separate
   process. HTTP and ConnectRPC share one HTTPS key cache and one directory.
   Each client submits a direct and a delegated approval. Look for `alice` and
   the nested `workflow` actor in the committed CloudEvents.
3. The [worker](src/bin/claims-events.rs) publishes those events to JetStream
   and updates a PostgreSQL projection. The runner publishes another copy of
   the `via-http` event, restarts the worker and checks that each event still
   has its original actor and one approval.

A fresh run prints these worker summaries.

```text
JetStream published=4 applied=4 duplicates=0
JetStream published=0 applied=0 duplicates=1
```

The runner stops the examples and removes its containers. Run
`mise run claims:approval` for the showcase and the focused suites.

| Command | What it exercises |
| --- | --- |
| `mise run claims:approval -- live` | The standalone server and clients without a broker |
| `mise run claims:approval -- dpop` | An HTTPS approval, a rejected proof replay and a retry with a fresh proof |
| `mise run claims:approval -- jetstream` | Duplicate publication, a failed consumer write, redelivery and one committed effect |
| `mise run claims:approval -- approval` | Direct, delegated, chained and private requests through both clients |
| `mise run claims:approval -- spice` | Grants, denials, revisions and caveats in SpiceDB |
| `mise run claims:approval -- outbox` | Atomic writes, competing approvals, rollback and delivery retries |

For a smaller example without Docker, see the [identity and document server](../../crates/trogon_claims_middleware/README.md#run-the-example).
The example package has no default features. The `live` and `jetstream`
features each enable `approval` and can be used independently.

## Approve a document with DPoP

Run `mise run claims:approval -- dpop` to send a signed request to
`POST /documents/{id}/approve`. The [HTTPS test](tests/dpop.rs) mounts
[a dedicated Axum router](src/approval/dpop.rs) with a shared
[DPoP verifier](../../crates/trogon_claims_jwt/DPOP.md). It accepts direct
callers only and uses the same directory, policy and transaction as the
bearer example.

Supply the public HTTPS authority from trusted configuration. The test uses
the bound loopback address. The router combines that authority with the
original request path and ignores host and forwarding headers. Serve it
over TLS and keep the verifier alive across requests so a repeated proof
receives `401` before the approval code runs.

## Keep the approval server running

Use the [standalone listener](src/bin/claims-approvals.rs) with your own
development services. It only accepts loopback addresses because it serves
plaintext HTTP. Use TLS for remote clients. Apply the
[PostgreSQL schema](src/approval/schema.sql) to an empty development database
and provision the [SpiceDB schema](tests/support/approval.zed) and grants
before sending requests. The listener never seeds either service.

Supply these environment variables through your development configuration.
Keep the service credential and database URL out of command lines and logs.

| Variable | Value |
| --- | --- |
| `CLAIMS_LISTEN` | Loopback IP and port, such as `127.0.0.1:8080`. Port zero chooses a free port. |
| `CLAIMS_ISSUER`, `CLAIMS_AUDIENCE` | Trusted issuer and audience of the access tokens |
| `CLAIMS_ALGORITHM` | `ES256` or `RS256` |
| `CLAIMS_NAME_CLAIM`, `CLAIMS_ROLE_CLAIM` | Required exact claim names. Set to `sub` and `roles` for the example issuer. |
| `CLAIMS_JWKS_URL` | Fixed HTTPS public key endpoint |
| `CLAIMS_ROOT_DER` | Optional path to a DER certificate replacing system roots for this key endpoint |
| `CLAIMS_DIRECTORY` | Path to a trusted mapping file such as [directory.json](directory.json) |
| `CLAIMS_SPICEDB_ENDPOINT`, `CLAIMS_SPICEDB_TOKEN` | SpiceDB origin and service credential without the Bearer prefix |
| `CLAIMS_POSTGRES_URL` | PostgreSQL connection URL |

```sh
mise exec -- cargo run --locked -p claims_server_example --features live --bin claims-approvals
```

Use the printed address until you stop the server with Ctrl-C. For example,
with the sample directory, grant `document:budget#reviewer@user:alice` in
SpiceDB and create a pending document in PostgreSQL.

```sql
INSERT INTO documents (id, author_id) VALUES ('budget', 'bob');
```

Supply a signed `at+jwt` access token for `account-a` in `APPROVAL_TOKEN`
through your client environment. With curl 8.3 or newer and port 8080, run

```sh
curl --variable %APPROVAL_TOKEN --expand-header 'Authorization: Bearer {{APPROVAL_TOKEN}}' \
  --include --request POST http://127.0.0.1:8080/documents/budget/approve
```

A successful approval returns HTTP 204. Calling the private route without
a credential returns an empty 404 with `Cache-Control: no-store`.

```sh
curl --include --request POST http://127.0.0.1:8080/private/documents/budget/approve
```

For ConnectRPC, use the [generated client example](tests/support/clients.rs).
It sends the same Authorization header and a Protobuf string containing
the document ID. Use another pending document for a second success.
The [live test](tests/live.rs) exercises both clients with credentials
from the same issuer and verifies the resulting actor history.

## Configure the middleware

Build the verifier, SpiceDB channel and database pool once at startup. This
fragment assumes the service supplies the URLs, directory JSON and service
credential from trusted configuration and has already applied the
[schema](src/approval/schema.sql).
The test uses an ephemeral certificate and installs its root on the verifier.

```rust
use std::time::Duration;
use claims_server_example::approval::{routes_with_directory, InMemoryDirectory};
use sqlx::PgPool;
use trogon_claims::{NameClaimType, RoleClaimType, WellKnownClaim};
use trogon_claims_jwt::{JwksConfig, JwksVerifier, SigningAlgorithm};
use trogon_claims_middleware::BearerAuth;
use trogon_claims_spicedb::{SpiceDb, SpiceDbConfig};

let verifier = JwksVerifier::builder(JwksConfig {
    issuer: "https://issuer.example",
    audience: "documents",
    jwks_url,
    signing_algorithm: SigningAlgorithm::Es256,
    name_claim_type: NameClaimType::new(WellKnownClaim::Sub.into()),
    role_claim_type: RoleClaimType::new(WellKnownClaim::Roles.into()),
})
.build()?;
let auth = BearerAuth::new(verifier);
let permissions = SpiceDb::connect(SpiceDbConfig {
    endpoint: spicedb_url,
    service_credential,
    deadline: Duration::from_secs(5),
}).await?;
let pool = PgPool::connect(database_url).await?;
let directory = InMemoryDirectory::from_json(directory_json)?;
let router = routes_with_directory(auth, permissions, pool, directory);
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
self.approve(self.delegated(caller)?, request.value).await?;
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

The [example directory](directory.json) maps the issuer and subject to
`user:alice`. It resolves the service by its issuer and either `sub: app-1`
or `client_id: assistant-client`. To supply your own resolver, implement
[Directory](src/approval/directory.rs) and pass it to `routes_with_directory`.
Resolve `PrincipalKey` by issuer and subject. Resolve `ActorKey` by issuer,
identifier kind and value. These lookups run synchronously, so use local data
or a preloaded index. Return `None` for unknown keys.

A delegated request needs a recognized user and current service
with a stated issuer. A `may_act` claim alone describes eligibility and
cannot establish who is acting.

For document `via-rpc`, the [SpiceDB schema](tests/support/approval.zed)
and [relationships](tests/support/spice.rs) require two grants.

1. Check `document:via-rpc#approve@user:alice` with `FullyConsistent`.
1. Check `user:alice#act_as@service:assistant` with
   `AtExactSnapshot(grant.checked_at().clone())` from the first check.

Only `HasPermission` passes. A direct request needs just the first check.
The [policy](../../crates/trogon_claims_authorization/README.md) requires
both delegated grants at one SpiceDB revision. The service checks before
looking up the document, then checks again at a fresh revision after
acquiring the PostgreSQL row lock. A revocation while the request waits
for the lock prevents both the approval and the event.

The final check determines authorization for this write. A later revocation
can still arrive before PostgreSQL commits. The two systems have separate
transactions. The [pilot](PILOT.md) exercises revocation on both sides of
the final check. The database limits lock waits to two seconds. A lock
timeout rolls back the transaction and allows a fresh attempt.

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
The [JetStream publisher](src/approval/jetstream.rs) waits for the expected
stream to confirm storage before recording `delivered_at`. An error or a
five-second timeout leaves the event pending. A crash after acknowledgement
and before commit can repeat delivery.

## Project approvals with JetStream

For the standalone example, apply [inbox.sql](src/approval/inbox.sql) to the
same database and supply `CLAIMS_POSTGRES_URL` and `CLAIMS_NATS_URL`. Use a
dedicated local NATS server with JetStream enabled and an address such as
`nats://127.0.0.1:4222`. The worker provisions a file-backed work queue
`CLAIMS_APPROVALS` on `example.document.approved.v2` and a durable pull
consumer `approval_projector`. The queue rejects new writes at 16 MiB.

```sh
mise exec -- cargo run --locked -p claims_server_example --features jetstream --bin claims-events
```

The worker drains available rows and messages. After an empty 500 ms pull
it checks the outbox and asks JetStream about pending and unacknowledged
deliveries before exiting. A restarted worker waits through the six-second
acknowledgement window for redelivery. Run the worker again after new
approvals or an interruption.

The consumer inserts the CloudEvent `(source, id)` and actor into
`approval_inbox` and increments `approval_totals` in one SQL statement.
Only the first insert can increment the count. The consumer waits for the
database commit before acknowledging the message. Inspect the projection with

```sql
SELECT document_id, approvals FROM approval_totals ORDER BY document_id;
```

The [restart test](tests/jetstream.rs) forces a failure after broker
acknowledgement, then forces a consumer rollback. Both copies reach the
consumer and only one approval counts.
