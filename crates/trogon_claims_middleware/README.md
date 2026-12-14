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
