# Run the approval pilot with Docker Compose

Start Docker with the Compose plugin installed. From the workspace root,
with OpenSSL and the project's Rust toolchain available, run

```sh
mise run claims:pilot
```

The [runner](../../.config/mise/tasks/claims/approval) starts fresh
[PostgreSQL, SpiceDB and JetStream services](compose.yaml) on loopback ports
as needed. Each suite runs PostgreSQL on a temporary in-memory filesystem.
Restarting the event worker leaves the database running. Stopping the
database discards its contents. Rust runs the issuer, HTTPS key endpoint,
approval listeners, clients and event worker on the host. The pilot generates
its own credentials and removes each Compose project and its volumes on exit.

## Read the results

- The [issuer tests](../../crates/trogon_claims_jwt/tests/verification.rs)
  exercise explicit name and role selection. The [DPoP verifier tests](../../crates/trogon_claims_jwt/tests/dpop.rs)
  check signed proofs against the request method, target and access token.
- The [DPoP approval test](tests/dpop.rs) starts a dedicated HTTPS listener
  with a temporary certificate. A signed request returns `204` and commits
  one approval and one event. Replaying it returns `401` with a DPoP
  challenge. A fresh proof for the approved document returns `409` because
  authentication succeeds and the document is no longer pending. Neither
  retry changes the row version or creates another event. Look for
  `HTTPS DPoP approval=204 replay=401 fresh=409 events=1`.
- The [policy tests](../../crates/trogon_claims_authorization/tests/policy.rs)
  require a grant for every check at a single revision.
- The [approval test](tests/approval.rs) holds a document lock and waits
  until PostgreSQL reports the request blocked. It revokes the user's
  permission or the service's delegation grant before releasing the lock.
  The request must fail and leave the document pending with no outbox event.
- The test also blocks the outbox insert after the final check and revokes
  the grant there. That approval commits once. HTTP and ConnectRPC retries
  both receive a denial.
- The [standalone bearer listener test](tests/live.rs) sends denied, direct
  and delegated requests over HTTP and ConnectRPC. It compares PostgreSQL
  row versions before and after the denials and checks that the outbox is
  empty. Each successful request must commit one approval and one event.
  In the delegated HTTP event, look for `alice`, then `workflow`, then
  `assistant`. The ConnectRPC request uses the same previous subject under a
  different issuer, so the previous actor receives an `unmapped:` identifier.
- After the worker exits, the test publishes another copy of the delegated
  HTTP event. The restarted worker must report
  `JetStream published=0 applied=0 duplicates=1`. The inbox must still match
  the original event IDs and actor histories, with one approval per document.
- The [recovery test](tests/jetstream.rs) also interrupts the delivery marker
  and rolls back the consumer's database write. The worker must process the
  redelivery without incrementing the approval count twice.

This run verifies the local deployment. It cannot establish how a hosted
issuer or a service's own grants behave. The authorization checks share a
SpiceDB revision. A later revocation can still occur before PostgreSQL commits.
See the [approval walkthrough](README.md#follow-a-delegated-approval) for
the request and consistency rules.
