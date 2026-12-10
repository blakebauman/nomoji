# 0005: How plugins are loaded

Status: accepted, 2026-12-10

## Context

A plugin is an ES module in the vault. The page's security policy allows scripts only from the app itself.

## Decision

The app serves plugins' files under the scheme `plugin:`, which the policy allows scripts from. It serves only the files of plugins that the user has allowed, from memory, at an address with their hash.

## Alternatives

- **`blob:` addresses.** The policy would have to allow scripts from `blob:`, which any injected script could make. Imports between a plugin's files would not work.
- **Evaluating the source.** That needs `unsafe-eval`.
- **A frame or a worker for each plugin.** These would be real walls, but the brief asks for plugins in the main window, and editor extensions could not work from elsewhere.

## Consequences

A plugin has the same powers as the window: `docs/plugins.md` says so.
