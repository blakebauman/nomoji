# 0002: How "only `turn` writes to the vault" is enforced

Status: accepted, 2026-12-09

## Context

Vault write functions must not be callable outside `turn`. Rust visibility stops at the crate, so `vault` cannot expose a function to `turn` alone.

## Decision

`vault` write functions are `pub`, and Clippy's `disallowed-methods` lists each one. `turn` allows the lint at its single call site. CI runs `clippy -D warnings`, and `web/scripts/check-architecture.mjs` fails if any crate but `vault`, for its own tests, also allows that lint.

## Alternatives

- **Move writes into `turn`.** The compiler would enforce it, but the brief puts atomic writes in `vault`.
- **A Cargo feature on `vault`.** Features unify across the workspace, so enabling it for `turn` enables it for everyone.

## Consequences

The rule is enforced by CI, not the compiler. The first write function, in M1, must add its `clippy.toml` entry in the same commit.
