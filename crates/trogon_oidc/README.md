# trogon_oidc

Reusable OpenID Connect discovery and authorization-code + PKCE primitives.

This crate owns provider metadata validation, HTTPS-only discovery, authorization
request construction, state and nonce binding, PKCE S256, authorization-code
exchange, refresh grants, and JWKS-backed ID-token validation. Applications retain browser
sessions, cookies, tenant mapping, credential custody, and provider token relay.

The authorization attempt is a server-side value that the application binds to
its own session or state store. Store it under its own `state` value, so that a
callback consumes only the attempt it belongs to and cannot discard a newer
login from the same browser. Pass the attempt to the code exchange and to
ID-token verification so the issuer, client ID, and nonce remain bound to the
same request. An attempt started with another provider is rejected before any
credential is sent.

An application keeps one shared `OidcClient` in its server state and stores the
serialized `AuthorizationAttempt` in its server-side session or state store.
The request and callback flow looks like this:

```rust,ignore
// Application startup, retained in shared server state
let config: DirectOidcConfig = load_config()?;
let oidc = OidcClient::discover(config.issuer.as_str()).await?;
let client_authentication = ClientAuthentication::ClientSecretBasic(ClientSecret::try_new(client_secret)?);

// Login endpoint
let attempt = oidc.authorization(
    config.client_id.as_str(),
    config.redirect_uri.as_str(),
    &["openid", "profile", "email"],
)?;
session.save(oidc_attempt_key(attempt.state()), &attempt).await?;
return redirect(attempt.url().clone());

// Callback endpoint, where `take` atomically removes and returns the entry
let attempt: AuthorizationAttempt = session.take(oidc_attempt_key(callback.state())).await?;
let tokens = oidc
    .exchange_code(&attempt, callback.state(), callback.code(), &client_authentication)
    .await?;
let id_token = tokens.id_token.as_ref().ok_or(OidcError::InvalidIdToken)?;
let policy = ClaimPolicy::default();
let original = oidc
    .verify_id_token_with_policy(id_token.expose_secret(), &attempt, &policy)
    .await?;
let identity = original.claims();
```

The application still owns the session implementation, user or tenant mapping,
and the claims it attaches to downstream requests. This crate owns the OIDC
protocol checks shared by those callers.

When the provider issues a refresh token, keep it in the server-side session.
Use the original issuer and client registration to renew the access token.
Serialize refreshes for each grant so concurrent requests cannot reuse a
rotated credential.

```rust,ignore
let renewed = oidc
    .refresh_token(&config.client_id, &refresh_token, &client_authentication)
    .await?;
if let Some(id_token) = &renewed.id_token {
    oidc.verify_refreshed_id_token(id_token.expose_secret(), &original, &policy)
        .await?;
}
let refresh_token = renewed.refresh_token.unwrap_or(refresh_token);
```

Save the new access token and refresh token together. The provider can omit
the refresh token when the original remains valid. A refresh response can also
omit the ID token. Keep the verified sign-in token as the reference for every
renewal. A refreshed ID token can omit the nonce. If supplied, it must match
the sign-in nonce. The verifier also checks the original issuer, subject,
audience, authorized party and any returned authentication time. End the
session if verification fails or the provider returns a blank replacement.

To restrict login to operators who used a one-time password and have a
verified email, request the `email` scope and pass a `ClaimPolicy` to
`verify_id_token_with_policy`.

```rust
use trogon_oidc::{ClaimMatcher, ClaimPolicy, WellKnownClaim};

let operators = ClaimMatcher::new(WellKnownClaim::Groups, "operators");
let otp = ClaimMatcher::new(WellKnownClaim::Amr, "otp");
let policy = ClaimPolicy::default()
    .require(operators)
    .require(otp)
    .require_verified_email();
# assert!(policy.requires_verified_email());
```

All rules must match the same verified ID token. Each matcher looks for an
exact string or an entry in a flat string array. Requiring `groups=operators`
and `groups=auditors` means the array must contain both values. The email
check requires a nonblank `email` and the boolean `email_verified: true`.
To require only a verified email, use `ClaimPolicy::default().require_verified_email()`.

Parse each setting, such as `team name=Console Operators`, as a `ClaimMatcher`
and pass it to `require`. A single setting also parses directly as a
`ClaimPolicy`. The first `=` separates the name from the value. Both must be
nonempty and free of surrounding whitespace and control characters.
`ClaimMatcher::new` takes both parts literally, so it also works for a name
containing `=` or a value with leading or trailing spaces.

```rust,ignore
let verified = oidc
    .verify_id_token_with_policy(id_token.expose_secret(), &attempt, &policy)
    .await?;
let subject = &verified.claims().subject;
let email = verified.raw_claims().verified_email();
```

`VerifiedIdToken` exposes the OIDC fields and the same duplicate-checked
`trogon_claims::RawClaims` used during verification. Pass the latter to
`Identity::ingest` for an application-specific projection. Use
`ClaimPolicy::default()` to access both views without requiring additional
claims. The existing `verify_id_token` returns only the OIDC view.

Client secrets, provider tokens, and the PKCE verifier are held as `secrecy`
values, so `Debug` output redacts them and reading one takes an explicit
`expose_secret` call. A serialized `AuthorizationAttempt` does contain the
verifier, because the callback needs it, so store it only server-side.

The client authentication method must match the client's registration. Use
`ClientAuthentication::Public` for a client without a secret,
`ClientSecretBasic` for the OpenID Connect default, and `ClientSecretPost` only
for a client registered for `client_secret_post`.

Signing keys are cached for five minutes. A token the cached set cannot verify
because its key ID is new, or because it has no key ID and the provider replaced
its only key, triggers one immediate refresh and then at most one every ten
seconds. A login that needs another refresh within that time fails and must be
started again, also when the last refresh failed or was abandoned. Treat
`UnknownKeyId` and `JwksUnavailable` as a prompt to sign in again. Providers must
give a replacement key a new key ID: a bad signature under a known key ID is
rejected without a refresh.

Authentication deployment settings are validated when they are constructed.
Applications can use the same constructors for code-defined settings, while
JSON or YAML configuration runs through the same constructors during
deserialization.

A deployment configures a browser sign-in, API bearer tokens, or both. The
browser sign-in is either `direct_oidc`, where the application runs the
authorization-code flow, or `trusted_proxy`, where a reverse proxy does. It is
never both, so the browser session has one owner.

```yaml
browser:
  mode: direct_oidc
  issuer: https://issuer.example
  client_id: console
  redirect_uri: https://console.example/auth/callback
  scopes: [openid, profile]
bearer:
  issuer: https://issuer.example
  audiences: [console-api]
```

API clients send their token in `Authorization`. When `bearer` is combined with
`trusted_proxy`, the proxy must forward its own token in
`X-Forwarded-Access-Token`, which is the default. Accept that header only from
the configured proxy networks. Adding `bearer` lets API clients authenticate
without passing through the proxy, so configure it only when that is intended.

`AuthConfig::request_credential` picks the one credential a request is
authenticated with, so every application combines the methods the same way:

- With `bearer` configured, an `Authorization` header decides. A malformed one is
  refused. It never falls back to the proxy token or the browser session.
- Otherwise the browser sign-in decides: the proxy's token when it comes from a
  trusted network, or the application's own session.
- A method that is not configured is ignored.

The credential is selected, not verified. When verification fails, answer 401
and do not try another method. Give API tokens an audience of their own. If the
bearer audience is the browser client's ID, that client's ID tokens also pass as
API tokens.

An application that forwards API tokens to the service that verifies them, such
as opaque API keys, uses `bearer_token` for the first step of the same rule. It
returns `None` only when the request has no `Authorization` header.

```rust,ignore
let config = AuthConfig::direct_oidc(
    "https://issuer.example",
    "console",
    "https://console.example/auth/callback",
    None,
    ["openid", "profile"],
)?
.with_bearer(JwtConfig::try_new("https://issuer.example", ["console-api"])?)?;

let proxy = AuthConfig::trusted_proxy(
    "https://issuer.example",
    "console",
    "X-Forwarded-Access-Token",
    ["10.0.0.0/8"],
)?;
```

There is no separate `validate` step. `Issuer`, `RedirectUri`, `ScopeSet`,
`TokenHeader`, `TrustedProxyNetworks`, and the audience types expose only
validated values through their constructors.
