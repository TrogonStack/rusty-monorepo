# trogon_oidc

Reusable OpenID Connect discovery and authorization-code + PKCE primitives.

This crate owns provider metadata validation, HTTPS-only discovery, authorization
request construction, state and nonce binding, PKCE S256, authorization-code
exchange, and JWKS-backed ID-token validation. Applications retain browser
sessions, cookies, tenant mapping, credential custody, and provider token relay.

The authorization attempt is an in-memory value that the application binds to
its own session or state store. Keep it until the callback, validate `state`
before exchanging the code, and pass the attempt to ID-token verification so
the client ID and nonce remain bound to the same request.
