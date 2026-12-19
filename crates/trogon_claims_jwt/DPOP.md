# Verify a DPoP request

Use this [RFC 9449](https://www.rfc-editor.org/rfc/rfc9449.html#section-7)
resource server verifier on routes that require proof of possession. Build
the issuer verifier with the same trusted settings as for bearer verification.
Create the DPoP verifier once at startup and share it across routes.

```rust
use std::num::NonZeroUsize;

use http::{Request, Uri};
use trogon_claims_jwt::{DpopPrincipal, DpopVerifier, JwksVerifier};
use trogon_claims_middleware::VerificationError;

fn startup(issuer: JwksVerifier) -> DpopVerifier {
    DpopVerifier::new(issuer, NonZeroUsize::new(10_000).expect("positive capacity"))
}

async fn authenticate<B>(
    verifier: &DpopVerifier,
    request: &Request<B>,
) -> Result<DpopPrincipal, VerificationError> {
    let target = Uri::builder()
        .scheme("https")
        .authority("api.example")
        .path_and_query(request.uri().path())
        .build()
        .map_err(|_| VerificationError::Invalid)?;
    verifier.verify(request.method(), &target, request.headers()).await
}
```

Use the external HTTPS origin and original path before any proxy or router
rewrite. Obtain them from trusted configuration and routing data. Ignore
untrusted host and forwarding headers. Check resource authorization separately
after authentication. Map `Invalid` to an authentication rejection and
`Unavailable` to a service failure. Never retry as bearer on a DPoP route.

Run the [HTTPS approval example](../../examples/claims_server/README.md#approve-a-document-with-dpop)
with `mise run claims:approval -- dpop` to see how the service distinguishes
a repeated proof from a new request for an already approved document.

## Accepted request

Send one `Authorization: DPoP <access-token>` and one `DPoP: <proof>` header.
Each value must fit in 16 KiB. The signed access token must meet the issuer
verifier's usual requirements and have only `jkt` in `cnf`. The proof must
use a protected header with `typ: dpop+jwt`, `alg: ES256` and a public P-256
`jwk`. The proof key's SHA-256 thumbprint must match the access token.

This profile accepts only these proof claims. It does not issue server nonces.

- `htm` matches the exact HTTP method.
- `htu` matches the external HTTPS URI without query or fragment. Host case
  and the default HTTPS port are normalized. Path bytes must match exactly.
- `ath` is the unpadded base64url SHA-256 digest of the access token.
- `iat` is an integer Unix timestamp in seconds. It must be at most the
  current time and less than 60 seconds old.
- `jti` is a fresh, nonblank proof ID of up to 128 bytes. Generate a new
  unpredictable ID for each attempt, including retries.

## Replay protection

Size the cache for peak accepted requests in a minute. It reserves each proof
ID per key for 60 seconds after acceptance, even if the client signs another
proof with that ID. Full caches reject new IDs with `Unavailable` until space
opens. Markers are local to a verifier and disappear on restart. Deployments
with independent replicas or overlapping restarts need shared replay protection
for the full acceptance window. Protect both headers from logging.
