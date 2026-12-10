# 0009. Cargo workspace layout

- Status: Accepted
- Date: 2026-12-10

## Context

The prototype (`kairos-rs`) was one crate. The plan needs clear boundaries
between storage, ingest, query, security, cluster and connectors.

## Decision

- One Cargo workspace, crates under `crates/` prefixed `kairox-`.
- Shared versions in `[workspace.dependencies]`; shared lints in
  `[workspace.lints]` (`unsafe_code = "forbid"`).
- `tests/` and `benches/` are workspace packages
  (`kairox-integration-tests`, `kairox-benches`).
- Edition 2024, stable toolchain pinned by `rust-toolchain.toml`.
- `cargo-deny` checks advisories, licenses and sources in CI.

## Consequences

Compile boundaries enforce the architecture. Adding a crate means adding it
to the workspace members and `[workspace.dependencies]`.
