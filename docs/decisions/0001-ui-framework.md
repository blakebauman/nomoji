# 0001: Svelte 5 for the UI

Status: accepted, 2026-12-09

## Decision

Use Svelte 5 with TypeScript 6.

## Why

- Solid's current release is 2.0.5, but the stable `vite-plugin-solid` (2.11.17) supports only Solid 1.x. Solid 2 support is in prerelease, so choosing Solid means an unreleased build plugin or the previous major version.
- Svelte 5's Vite plugin is stable on Vite 8.
- Svelte's compiler reports accessibility problems at build time, which supports the accessibility requirement.

## Consequences

- `svelte-check` 4.7 supports TypeScript 5 and 6, so the repo stays off TypeScript 7 until it catches up.
- `packages/editor` stays framework-free, so this choice does not reach the editor.
