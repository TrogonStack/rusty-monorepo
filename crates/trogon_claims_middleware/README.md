# trogon_claims_middleware

Authenticate bearer credentials on selected Axum routes and ConnectRPC methods.
Both adapters share a single application verifier. Each successful request gets
an immutable `Arc<Principal<C>>` in its extensions.

## Run the example

From the workspace root, run

```sh
mise exec -- cargo run --locked -p claims_server_example --features server --bin claims-server
```

The [example](../../examples/claims_server/src/main.rs) binds an ephemeral port on
`127.0.0.1`, checks the responses and shuts down. Cargo builds the
[service definition](../../examples/claims_server/identity.proto) with `protox`
and `connectrpc-build` when the example's `server` feature is enabled.
No system `protoc` installation is required.

| HTTP route and unary Connect method | Missing or wrong-audience JWT | Accepted JWT |
| --- | --- | --- |
| `GET /me` and `WhoAmI` | 401, `unauthenticated` | 200 |
| `GET /private` and `PrivateWhoAmI` | 404, `not_found` | 200 |

The client checks that both transports return `subject=reader member=true` for
the accepted JWT. It checks the error codes on the Connect JSON responses.

The [example issuer](../../examples/claims_server/src/issuer.rs) creates an
in-memory key for one run. Use your configured issuer and verification policy
in a deployed service. Send bearer credentials over TLS outside this loopback
example.

### Approve a document on behalf of a user

Run `mise run claims:approval -- showcase` with Docker and OpenSSL to exercise the
[approval example](../../examples/claims_server/README.md). HTTP and ConnectRPC
share a JWT verifier, check the user and service grants in SpiceDB, and commit
the approval and its CloudEvent together in PostgreSQL. A separate worker
delivers the event through JetStream and applies it once per source and ID.

### Read and watch a document

The [document service](../../examples/claims_server/src/documents.rs) uses
one authorization function for `GET /documents/budget`, `GetDocument` and
`WatchDocument`. The example grants access to the reader and editor in
tenant blue. A guest from blue and a reader from another tenant get a denial.
The [client](../../examples/claims_server/src/document_client.rs) exercises the
HTTP routes and the generated Connect client with binary Protobuf messages.

| Lookup | HTTP and unary Connect | Private route and method |
| --- | --- | --- |
| Allowed | 200 | 200 |
| Denied | 403, `permission_denied` | 404, `not_found` |
| Absent | 404, `not_found` | 404, `not_found` |
| Store unavailable | 503, `unavailable` | 503, `unavailable` |

The private HTTP subtree includes its fallback. The private Connect methods
select concealment by generated method spec. A denied watch ends before
the first revision. Read the stream result even if HTTP returned 200.

The example opens two watches on `budget`. Both callers see `budget v1`.
When the application publishes `budget v2` with access limited to the
editor, the reader gets `permission_denied` and the editor receives the
revision. Each update carries the document and its current readers together.
Tokio's watch channel keeps the latest snapshot, so a slow consumer can
skip intermediate revisions.

The interceptor authenticates once. The handler requires `exp`, bounds
idle waits by the remaining lifetime and checks expiry and access again
before sending each revision. An expired watch ends with `unauthenticated`.
Watching `interrupted` delivers one revision and then `unavailable`.
These terminal errors apply to both public and private watches. Concealment
only applies when establishing the stream. Data already sent stays visible.

Run the [stream tests](../../examples/claims_server/src/documents_tests.rs)
with a controlled clock and the generated Connect client.

```sh
mise exec -- cargo test --locked -p claims_server_example --features server --bin claims-server
```

## Protect a service

1. Implement [`BearerVerifier`](src/lib.rs) for your verifier and choose its
   `Claims` type. Call `token.expose_for_verification()` only at the verification
   boundary. For a JWT, verify its signature, allowed algorithms, issuer, audience,
   lifetime and intended use before projecting claims. Bound external calls with
   a timeout. Connect runs the head interceptor before the RPC deadline.
2. Construct `let auth = BearerAuth::new(verifier);`. Clones share the verifier.
   Each request is authenticated independently.
3. Enable the adapter features you use on `trogon_claims_middleware`.

| Feature | Registration | Handler |
| --- | --- | --- |
| None (default) | `auth.authenticate(headers).await` | Use the returned shared principal |
| `axum` | `route_layer(from_fn_with_state(auth, require_bearer::<Verifier>))` | Extract `AuthenticatedPrincipal<C>` |
| `connectrpc` | `service.with_interceptor(auth)` | Call `authenticated::<C>(&ctx)?` |

When serving both on one listener, apply the Axum layer to the HTTP routes
before adding the Connect fallback. The interceptor then handles RPC requests
once and preserves Connect errors. Cargo features select integrations. Register
the middleware on every route or service that requires authentication.

The middleware accepts one Authorization header. Under the default
`RejectionPolicy::Challenge`, a missing credential gets a Bearer challenge.
A malformed or rejected credential gets an invalid-token challenge.
A verifier outage returns HTTP 503 or Connect `unavailable` without
a challenge. An anonymous primary cannot pass verification.

The application owns resource authorization, trusted session storage, and
verification of any required proof of possession. A stored assertion alone
cannot supply fresh proof. For Axum refinements see the
[claims guide](../trogon_claims/README.md#challenges).

### Verify issuer access tokens

The optional [JWT provider](../trogon_claims_jwt/README.md) implements
`BearerVerifier`. Supply the issuer, audience and HTTPS key source from
trusted application configuration. Choose a single signing algorithm.

```rust
use trogon_claims::{NameClaimType, RoleClaimType, WellKnownClaim};
use trogon_claims_jwt::{JwksConfig, JwksVerifier, SigningAlgorithm};
use trogon_claims_middleware::BearerAuth;

let verifier = JwksVerifier::builder(JwksConfig {
    issuer,
    audience,
    jwks_url,
    signing_algorithm: SigningAlgorithm::Es256,
    name_claim_type: NameClaimType::new(WellKnownClaim::Sub.into()),
    role_claim_type: RoleClaimType::new(WellKnownClaim::Roles.into()),
})
.build()?;
let auth = BearerAuth::new(verifier);
```

Share this verifier across requests to share its key cache. Choose both
selectors according to the issuer's claim definitions. The bearer adapter
rejects sender-constrained credentials. Use the [DPoP verifier](../trogon_claims_jwt/DPOP.md)
for proof-bound requests or check the peer certificate for mutual TLS.

### Require a classified, direct caller with fresh proof

Use the same requirements in an Axum extractor and a Connect handler.

```rust
use trogon_claims::{
    AuthenticatedPrincipal, Classified, Direct, DynamicClaims, MutualTls,
    Refined, SenderConstrained,
};
use trogon_claims_middleware::connectrpc::{refined, step_up};

type Required = Refined<Classified, Direct, SenderConstrained<MutualTls>>;
type Caller = AuthenticatedPrincipal<DynamicClaims, Required>;

// Axum extracts Caller as a handler argument. In a Connect handler use
let caller: Caller = refined(&ctx)?;
requirement.check(caller.context(), now).map_err(step_up)?;
```

Construct `trogon_claims::request::StepUpRequirement` from the accepted
authentication contexts and maximum age for the operation. Supply a trusted
current time. The application decides which classifications, actors and
resources to accept. The `connectrpc` feature enables the shared `request`
API without pulling in the Axum extractor.

### Restore a session over mutual TLS

Run the [TLS integration test](../../examples/claims_server/tests/session.rs)
with ephemeral certificates and a temporary SQLite database.

```sh
mise exec -- cargo test --locked -p claims_server_example --features session-test --test session
```

Issue a session only for an authenticated primary whose certificate binding
comes from a trusted login. Protect the database directory, backups and
journals. The [session provider](../trogon_claims_session/src/lib.rs) hashes
session handles but stores the claims in plaintext. It caps the session at
the earliest credential expiry and checks expiry and revocation on each
request. For logout after a restart, parse the presented handle with
`SessionToken::from_authorization` and call `store.revoke` after authenticating
the client. Schedule `purge_expired` for cleanup.

Require verified client certificates and disable TLS resumption. Build
`store.for_connection` and its `BearerAuth` separately for each completed
handshake. Attach `PresentedProof<MutualTls>` from its peer thumbprint to
both routes and RPC extensions. Keep the store shared. Reclassify the
primary from trusted application data on every restore. Never source proof
from request headers or reuse one connection's verifier on another.

## Conceal a route or RPC method

Choose `RejectionPolicy::Conceal` when callers should get the same response for
a missing resource and one they cannot access. For example, a document lookup
can return 403 for a document in another tenant and 404 for an absent document.
The layer will present both as 404. The handler still owns the access check.

```rust
use trogon_claims_middleware::RejectionPolicy;

let private = auth.clone().with_rejection_policy(RejectionPolicy::Conceal);
let rpc_auth = auth.clone().with_method_rejection_policy(
    IDENTITY_SERVICE_PRIVATE_WHO_AM_I_SPEC,
    RejectionPolicy::Conceal,
);
```

Pass `private` to `from_fn_with_state` on the selected Axum route. Install
`rpc_auth` with `with_interceptor` on the Connect service. The generated
method spec selects an exact procedure. A method override takes precedence
over the service default. Other clones keep their original settings.

- Axum replaces 401, 403 and 404 responses inside the protected route with
  an empty 404. It discards the original body and headers.
- Connect maps `unauthenticated`, `permission_denied` and `not_found` to a
  generic `not_found` error. This covers head checks, unary calls and stream
  establishment. Check access before starting a stream. Once streaming begins,
  the interceptor cannot change the HTTP status or conceal later messages.
- Concealed responses omit `WWW-Authenticate` and set `Cache-Control: no-store`.
  Clients that rely on a 401 challenge to refresh credentials will see a 404.
  Configuration errors and verifier outages still surface as 500 and 503.
- Use `with_concealment_observer` for local counters by `ConcealmentReason`.
  The callback runs inline and receives only the reason. Direct calls to
  `auth.authenticate(headers)` still return the original authentication error.

The policy covers responses inside the layer. Apply the same response shape
to any separate application fallback if it also needs to look identical.

Run `mise run claims:middleware` for the feature matrix, strict Clippy and
rustdoc checks, and the loopback demonstration.
