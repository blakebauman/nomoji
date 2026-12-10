# 0004: All TypeScript and its tooling live in `web/`

Status: accepted, 2026-12-09

## Decision

Rust and TypeScript do not share directories. This replaces the original layout, which mixed them under `apps/`, `packages/` and `plugins/`.

```
apps/desktop/     Rust: the Tauri shell
crates/           Rust: the core, with no Tauri dependency
web/
  app/            the window's UI
  editor/         CodeMirror setup
  ipc/            generated bindings
  plugin-api/     public plugin types
  plugins/        bundled plugins
  scripts/        repository checks
```

`package.json`, the pnpm workspace and lockfile, and `biome.json` are in `web/` too, so the root holds only Cargo files.

## Consequences

- `web/scripts/check-architecture.mjs` fails on frontend source or tooling outside `web/`.
- pnpm commands run from `web/`, or from the root as `pnpm -C web dev`.
