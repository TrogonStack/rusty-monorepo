# trogon_claims_jwt

Use an issuer's public JSON Web Key Set (JWKS) to authenticate signed bearer
or [DPoP-bound access tokens](DPOP.md) on Tokio. Add this crate to the service that verifies JWTs.
Enable the `axum` or `connectrpc` features on
[`trogon_claims_middleware`](../trogon_claims_middleware/README.md) for the
transports the service uses.

## Configure one trusted issuer

```rust
use trogon_claims::{NameClaimType, RoleClaimType, WellKnownClaim};
use trogon_claims_jwt::{ConfigurationError, JwksConfig, JwksVerifier, SigningAlgorithm};
use trogon_claims_middleware::BearerAuth;

fn authentication() -> Result<BearerAuth<JwksVerifier>, ConfigurationError> {
    let verifier = JwksVerifier::builder(JwksConfig {
        issuer: "https://issuer.example",
        audience: "documents",
        jwks_url: "https://issuer.example/keys",
        signing_algorithm: SigningAlgorithm::Es256,
        name_claim_type: NameClaimType::new(WellKnownClaim::Sub.into()),
        role_claim_type: RoleClaimType::new(WellKnownClaim::Roles.into()),
    })
    .build()?;
    Ok(BearerAuth::new(verifier))
}
```

Set `issuer` to the exact `iss` value and `audience` to the identifier of
the service receiving the token. The verifier fetches keys from `jwks_url`.
Choose these settings from trusted configuration. The example expects
ES256 with P-256. Use `SigningAlgorithm::Rs256` for an issuer using RS256.
Build one verifier at startup and share `auth` across routes and services.
The first eligible request fetches keys. Each request verifies its own token.

The verifier accepts compact JWTs up to 16 KiB. It requires a nonempty
`kid` and a token type of `at+jwt` or
`application/at+jwt`. It checks the signature, exact issuer, audience
membership and nonempty subject. The bearer verifier rejects tokens containing
`cnf`. Use [`DpopVerifier`](DPOP.md) for a DPoP route with a `cnf.jkt` binding.

Every token must include a numeric expiration time (`exp`). The verifier
rejects the token at that instant. If the token also specifies a numeric
start time (`nbf`), the verifier accepts it from that instant onward until
expiration. It compares both timestamps at nanosecond precision with zero
clock leeway. Keep the service clock synchronized.

## Choose name and role claims

`JwksConfig` requires typed selectors. To migrate an existing verifier, add
the `name_claim_type` and `role_claim_type` settings shown above to preserve
the previous `sub` and `roles` behavior. The configuration owns its selectors.
Use `clone()` when reusing the same settings across builders.

Select only the claims your issuer defines for display names and roles.
For example, an issuer might supply a username and a custom role list.

```rust
use trogon_claims::{ClaimType, NameClaimType, RoleClaimType, WellKnownClaim};

let name_claim_type = NameClaimType::new(WellKnownClaim::PreferredUsername.into());
let roles = ClaimType::try_new("https://issuer.example/permissions")?;
let role_claim_type = RoleClaimType::new(roles);
# Ok::<(), trogon_claims::ValueObjectError>(())
```

Missing selected claims yield no name or roles. The verifier never falls
back to `sub` or merges `groups` into the chosen role list. Both bearer and
DPoP principals keep the original `(iss, sub)` key. The application decides
who may access each resource.

## Plan rotation and outages

- Serve the JWKS directly over HTTPS. The client uses platform roots by
  default, ignores proxy settings and rejects redirects. For a private issuer,
  `trusted_root_der` replaces the roots with a single trusted DER certificate.
- The response must fit in 64 KiB. A usable set has one or more verification
  keys for the selected algorithm, with unique key IDs. A malformed or
  unavailable set returns `Unavailable`. An unknown ID in a current set
  returns `Invalid`.
- By default, cache keys for five minutes and allow one refresh every
  30 seconds on a miss. Set `cache_ttl` and `refresh_interval` independently
  on the builder. Both must be positive and the refresh interval must fit
  within the cache lifetime. Publish new keys before signing with them and
  use a new ID for each rotation.
  Allow for the refresh interval before sending tokens with the new ID.
  Retired keys can remain usable until the cache expires.
- A refresh replaces the whole set on success. During an outage, cached keys
  remain usable only until their original expiry. The default two-second
  timeout includes waiting for another request to finish refreshing.
  Override it with `timeout`.

Run `mise exec -- cargo test --locked -p trogon_claims_jwt` for the loopback
HTTPS tests. They generate all signing keys and certificates in memory.
