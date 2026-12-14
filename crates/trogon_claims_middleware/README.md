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
`127.0.0.1`, sends six requests, checks the responses and shuts down. It calls
`GET /me` and the unary Connect method `POST /example.v1.IdentityService/WhoAmI`
using Connect JSON. Cargo builds the [service definition](../../examples/claims_server/identity.proto)
with `protox` and `connectrpc-build` when the example's `server` feature is enabled.
No system `protoc` installation is required.

Both routes return 401 for a missing credential or a signed JWT intended for a
different audience. An accepted JWT yields
`200 OK subject=reader member=true`. The RPC client also checks the
`unauthenticated` error code.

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

The middleware accepts one Authorization header. A missing credential gets a
Bearer challenge. A malformed or rejected credential gets an invalid-token
challenge. A verifier outage returns HTTP 503 or Connect `unavailable` without
a challenge. An anonymous primary cannot pass verification.

The application owns resource authorization, trusted session storage, and
verification of any required proof of possession. A stored assertion alone
cannot supply fresh proof. For Axum refinements see the
[claims guide](../trogon_claims/README.md#challenges).

Run `mise run claims:middleware` for the feature matrix, strict Clippy and
rustdoc checks, and the loopback demonstration.
