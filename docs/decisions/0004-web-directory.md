# 0004: All TypeScript lives in `web/`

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

`package.json`, `pnpm-workspace.yaml`, `pnpm-lock.yaml` and `biome.json` stay at the root so that `pnpm dev` works from there.

## Consequences

`web/scripts/check-architecture.mjs` fails on frontend source files outside `web/`.
