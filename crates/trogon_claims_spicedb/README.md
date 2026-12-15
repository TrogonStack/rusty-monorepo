# trogon_claims_spicedb

Check permissions through SpiceDB's Authzed v1 gRPC API. The application supplies
a validated `trogon_claims::CheckRequest` with an explicit consistency requirement.
Only `CheckOutcome::HasPermission` grants access.

## Check a document permission

Create a client once during application startup on Tokio. Clones share the
underlying HTTP/2 channel. Supply the server's service credential through
trusted configuration. Keep that credential separate from the request's JWT.

```rust
use std::time::Duration;

use trogon_claims::{
    CheckOutcome, CheckRequest, ObjectReference, RelationName, SubjectReference,
};
use trogon_claims_spicedb::{Consistency, SpiceDb, SpiceDbConfig, SpiceDbError};

async fn connect(service_credential: &str) -> Result<SpiceDb, SpiceDbError> {
    SpiceDb::connect(SpiceDbConfig {
        endpoint: "https://permissions.example.org:50051",
        service_credential,
        deadline: Duration::from_secs(2),
    }).await
}

async fn can_approve(
    client: &SpiceDb,
    document: ObjectReference,
    user: &SubjectReference,
) -> Result<bool, SpiceDbError> {
    let approve = RelationName::try_new("approve").expect("fixed permission");
    let check = CheckRequest::new(document, approve, user, None);
    let decision = client.check(&check, Consistency::FullyConsistent).await?;
    Ok(matches!(decision.outcome(), CheckOutcome::HasPermission))
}
```

Pass the service credential without a `Bearer` prefix. The deadline applies
separately to the initial connection and each permission check.

Use the same resource and subject identifiers as the relationship writer.
For example, resolve the verified issuer and subject to a local account
before constructing `user:alice`. For delegated operations, check the
service's authority to act on behalf of the account as well as the account's
permission on the document.

Run `mise run claims:approval` with Docker and OpenSSL to follow a
[delegated approval](../../examples/claims_server/README.md#follow-a-delegated-approval)
from the signed request through both permission checks to the PostgreSQL outbox.

## Choose a snapshot

- `FullyConsistent` requests the latest available snapshot.
- `AtLeastAsFresh(token)` requires a snapshot at least as recent as a trusted
  write or check. Retain the token returned by the relationship writer when
  a subsequent read must observe that write.
- `AtExactSnapshot(token)` pins related checks to one revision. A revision
  outside the datastore's retention window can fail.
- `MinimizeLatency` allows an older snapshot. Recent revocations might still
  be absent from that snapshot.

Use `decision.checked_at().clone()` to reuse the returned revision. Persist
it with `ZedToken::as_str` and restore it with `ZedToken::try_new`. Treat it
as opaque and obtain it from trusted state.

## Handle caveats and errors

Pass a `CheckContext` as the final argument to `CheckRequest::new` for
caveated relationships. The adapter applies the context's conversion and
size checks before sending the RPC. A `Conditional` result names missing
parameters. Deny access or obtain those values from trusted sources and
check again. Keep parameter names out of public responses.

`SpiceDbError` distinguishes configuration, context conversion, transport,
deadline, gRPC status and malformed response failures. Fail closed on error.
A service outage can be returned as HTTP 503 or Connect `unavailable`.
The adapter forwards the configured deadline in gRPC metadata and bounds the
local wait, including channel readiness. Each check makes one RPC.

Use an HTTPS origin with the system's trusted roots. Plaintext HTTP is
accepted only for a loopback IP literal such as `http://127.0.0.1:50051`.
