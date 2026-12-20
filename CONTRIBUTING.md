# Contributing

## Setup

```bash
git clone https://github.com/TrogonStack/rusty-monorepo.git
cd rusty-monorepo
mise run setup
```

Setup installs Rust, the shared policy lint tools and their pinned nightly, then
builds the workspace. Install optional tools with `mise install` only when needed,
for example `mise install cargo:cargo-audit` before a dependency audit.

## Before Submitting

Run the verification suite:

```bash
mise run check
```

This runs workspace formatting, strict Clippy, unit/integration and documentation
tests, shared policy lints across all features and targets, and the claims
dependency, feature-boundary and documentation checks. All must pass before merge.

For a focused claims change, run `mise run claims:check`. Task implementations
live under `.config/mise/tasks/`, following
[ADR 6647967335](https://github.com/straw-hat-team/adr/blob/af44966a0b1fd8422ab3749013a5e3dcac622e02/src/adrs/6647967335/README.md).

The workspace Clippy policy, split across `Cargo.toml` and `clippy.toml`, mirrors `policies/rust/`, the reference copy shared with other repositories. Change them together.

Policy checks build the lint library from this checkout using its pinned nightly:

```bash
mise run lints:run
```

The workspace selects the portable profile in `dylint.toml` because `trg` owns
its environment and telemetry adapters. Structural and safety rules remain
active. Keep deliberate exceptions local and state their technical reason in
`cfg_attr(dylint_lib = "trogon_dylint_lints", expect(rule, reason = "..."))`.
CI runs the workspace checks alongside the lint library's UI tests.

Preserve module boundaries when fixing layout lints. Never widen visibility
to `pub(super)`, `pub(crate)` or `pub`, add a re-export, or expose a test hook
just to move a test. Move a test to `tests/` only if it can exercise the same
behavior through the existing public API. Keep tests that need internal
access in the owning module's `#[cfg(test)] mod tests`. If a layout rule
conflicts with that boundary, use a reasoned expectation on the affected item.

During migration, `mise run lints:run` uses `--force-warn` for
`multiple_types_per_file` alone. Rust reports these warnings even at sites
with a local exception. Run `mise run lints:run --strict` to honor local
exceptions and treat remaining layout violations as errors under the
workspace's `-D warnings`.

## Licensing

New Rust crates inherit the [workspace licensing policy](README.md#licensing)
with `license.workspace = true` and include a matching `LICENSE` file.

## Commit Messages

Use [Conventional Commits](https://www.conventionalcommits.org/):

```
<type>(<scope>): <subject>
```

Types: `feat`, `fix`, `chore`
