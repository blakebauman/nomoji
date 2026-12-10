# 0003: Where IPC bindings are generated

Status: accepted, 2026-12-09

## Context

The brief has `crates/bindings` generate `packages/ipc` using `tauri-specta`, and also forbids `crates/*` from depending on Tauri. `tauri-specta` depends on Tauri, so one crate cannot do both.

## Decision

`crates/bindings` owns the IPC types and depends on `specta` only. `apps/desktop` owns the commands, and its `export-bindings` example writes `packages/ipc/src/bindings.ts`. `pnpm gen:ipc` runs it.

## Consequences

- The no-Tauri rule holds for every crate.
- specta 2 is a release candidate, so its versions are pinned exactly. `tauri-specta` rc.30 also accepts the Tauri 3 alpha, so the repo uses rc.29, which requires Tauri 2.
