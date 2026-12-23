# trogon_oidc

Reusable OpenID Connect discovery and authorization-code + PKCE primitives.

This crate owns provider metadata validation, HTTPS-only discovery, authorization
request construction, state and nonce binding, PKCE S256, authorization-code
exchange, and JWKS-backed ID-token validation. Applications retain browser
sessions, cookies, tenant mapping, credential custody, and provider token relay.

The authorization attempt is a server-side value that the application binds to
its own session or state store. Keep it until the callback, validate `state`
before exchanging the code, and pass the attempt to ID-token verification so
the client ID and nonce remain bound to the same request.

An application keeps one shared `OidcClient` in its server state and stores the
serialized `AuthorizationAttempt` in its server-side session or state store.
The request and callback flow looks like this:

```rust,ignore
// Application startup, retained in shared server state
let oidc = OidcClient::discover(&config.issuer).await?;

// Login endpoint
let attempt = oidc.authorization(
    &config.client_id,
    &config.redirect_uri,
    &["openid", "profile", "email"],
)?;
session.save("oidc_attempt", &attempt).await?;
return redirect(attempt.url().clone());

// Callback endpoint
let attempt: AuthorizationAttempt = session.take("oidc_attempt").await?;
let tokens = oidc
    .exchange_code(&attempt, callback.state(), callback.code(), config.client_secret.as_deref())
    .await?;
let id_token = tokens.id_token.as_deref().ok_or(OidcError::InvalidIdToken)?;
let identity = oidc.verify_id_token(id_token, &attempt).await?;
```

The application still owns the session implementation, user or tenant mapping,
and the claims it attaches to downstream requests. This crate owns the OIDC
protocol checks shared by those callers.

Authentication deployment settings are validated when they are constructed.
Applications can use the same constructors for code-defined settings, while
JSON or YAML configuration keeps the tagged `mode` shape and runs through the
same constructors during deserialization.

```rust,ignore
let config = AuthConfig::direct_oidc(
    "https://issuer.example",
    "console",
    "https://console.example/auth/callback",
    None,
    ["openid", "profile"],
)?;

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
