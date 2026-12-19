<div align="center">
  <img src="./logo.png" alt="Logo" width="300"> 
</div>

<div align="center">

# Rusty MonoRepo

A Rust-based monorepo for building multiple projects.

</div>

## Projects

- [`trg`](crates/trg/README.md): see the [`trg` documentation](crates/trg/docs/README.md).
- [`trogon_claims`](crates/trogon_claims/README.md) models users and delegated actors. [Verify JWT and DPoP requests](crates/trogon_claims_jwt/README.md) and [apply authorization policies](crates/trogon_claims_authorization/README.md). Run the [Docker Compose pilot](examples/claims_server/PILOT.md) with Axum, ConnectRPC, SpiceDB, PostgreSQL and JetStream.
- [`trogon_dylint_lints`](crates/trogon_dylint_lints/README.md): a [Dylint](https://github.com/trailofbits/dylint) library of Rust policy lints.
- [`trogon_object_id`](crates/trogon_object_id/README.md): domain-specific prefixed identifiers with compile-time type and union checks.
- [`trogon_uuid`](crates/trogon_uuid/README.md): static UUIDv5 identity recipes with typed inputs.

## Licensing

New Rust crates use the workspace's Apache-2.0 license. Package-specific licenses
are declared in crate manifests and local `LICENSE` files. The root
[MIT license](LICENSE) applies to repository files without a more specific license.
See [Contributing](CONTRIBUTING.md#licensing) when adding a crate.
