# NOMOJI

A local-first markdown knowledge base where people and AI agents work in the same vault. It is in early development: you can open a folder, edit and organize its notes, and let agents work in it under your review.

- [Use agents](docs/agents.md)
- [Security](docs/security.md)
- [Releasing](docs/releasing.md)

## Develop

You need Node 24 or later, pnpm 10, Rust (the version in `rust-toolchain.toml` installs itself through rustup), and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for your OS.

```sh
cd web
pnpm install
pnpm dev
```

Run these from `web/`:

| Command                   | What it does                                                                                 |
| ------------------------- | -------------------------------------------------------------------------------------------- |
| `pnpm dev`                | Open the app with hot reload                                                                 |
| `pnpm build`              | Build an installable app                                                                     |
| `pnpm lint`               | Biome, rustfmt and Clippy                                                                    |
| `pnpm typecheck`          | Check TypeScript and Svelte                                                                  |
| `pnpm test`               | Rust and Vitest tests                                                                        |
| `pnpm test:e2e`           | Playwright tests. Run `pnpm --filter @nomoji/ui exec playwright install chromium webkit` once first |
| `pnpm gen:ipc`            | Regenerate `web/ipc` after changing a command or an IPC type                                 |
| `pnpm check:ipc`          | Fail if `web/ipc` is out of date                                                             |
| `pnpm check:architecture` | Fail on a forbidden dependency                                                               |
| `pnpm check:app`          | Start the real app, and fail if plugins, diagrams or the graph don't work in it              |

Rust is in `crates/` (the core) and `apps/desktop/` (the Tauri shell). TypeScript and its tooling are in `web/`.

Design decisions are in `docs/decisions/` and milestone plans are in `docs/plans/`.

## License

[Apache-2.0](LICENSE)
