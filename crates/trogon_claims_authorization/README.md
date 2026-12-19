# trogon_claims_authorization

Require every permission for an operation at one revision. A policy always
starts with a requirement. An empty list of checks cannot grant access.

## Authorize a delegated request

Enable the `spicedb` feature to evaluate `trogon_claims::CheckRequest` values
with a shared `trogon_claims_spicedb::SpiceDb` client. Build the checks from
trusted resource identifiers and the authenticated subject and current actor.
Prior actors belong in the audit history.

```rust
# #[cfg(feature = "spicedb")]
# {
use trogon_claims::CheckRequest;
use trogon_claims_authorization::{AuthorizationError, Policy};
use trogon_claims_spicedb::{SpiceDb, SpiceDbError, ZedToken};

async fn authorize(
    permissions: &SpiceDb,
    can_approve: CheckRequest,
    can_act_as: CheckRequest,
) -> Result<ZedToken, AuthorizationError<SpiceDbError>> {
    Policy::require(can_approve).and(can_act_as).authorize(permissions).await
}
# }
```

Use `Policy::require(can_approve)` alone for a direct request.
For another backend, implement `Evaluator` for the application's requirement
type. The default build has no network or runtime dependencies.

## Interpret the result

Each call to `authorize` starts with a fresh check. Further checks use the
exact revision of that grant. This prevents combining permissions that never
coexisted. Only `Ok(revision)` authorizes the operation. A denial, an unmet
condition, an inconsistent revision or a backend error stops evaluation.

The [approval example](../../examples/claims_server/src/approval/mod.rs)
checks before looking up the document, then evaluates the policy afresh
under the PostgreSQL row lock. The latter SpiceDB revision is the authorization
point. A revocation while waiting for the document lock prevents both writes.
If the revocation arrives while the authorized transaction waits to insert its
outbox event, the write can commit. Subsequent requests require a fresh grant.
Run [the approval test](../../examples/claims_server/tests/approval.rs) with
`mise run claims:approval -- approval` to exercise both cases.
