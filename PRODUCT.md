# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

NOMOJI is a desktop app for macOS, Windows and Linux. Its interface is one web UI (Svelte) inside Tauri, shared by all three.

## Users

The primary user is NOMOJI's maintainer, who builds it for their own work: keeping Markdown notes and having AI agents work in them. A wider audience is undecided.

## Product Purpose

A local-first Markdown knowledge base where people and AI agents work in the same vault. The user opens a folder, writes and organizes notes, and lets agents work in it under review.

It is in early development.

## Positioning

Accountable agent work. Everything an agent changes is part of a turn, with a memo saying what it did, which the user can review and revert as a whole. What an agent may do comes only from its settings, and code that never sees a note's text enforces it. Nothing depends on the model resisting what it reads.

## Operating Context

- A vault is any folder of Markdown files. NOMOJI keeps its history, settings and plugins in a hidden `.nomoji` folder inside it.
- Agents either run in NOMOJI on a model the user chooses, including one on their own computer, or are other programs that connect over MCP, such as Claude Code.
- The main loop: give an agent a scope, start it or let it connect, approve what waits for approval, read its memo, review its changes, then keep or revert them.
- The user keeps writing meanwhile. Opening a note takes it from any agent, and waiting for an approval never stops the user from editing.
- Other programs may change the same files. Those changes are recorded too.

## Capabilities and Constraints

What exists:

- Editor with live preview, including tables, math, diagrams, embeds, callouts and code.
- Explorer, tabs, split panes, quick switcher and command palette.
- Links, backlinks, unlinked mentions, tags and search.
- Graph of the vault and of the notes around the current one, showing what agents changed.
- History, diffs, review inbox, revert and conflict handling.
- Agent settings, runs and approvals.
- Plugins and CSS snippets. Light and dark themes.

What holds it in place:

- NOMOJI sends nothing anywhere unless the user starts an agent on a model or switches on a plugin that does. There is no telemetry, and images from the web aren't loaded.
- The window's security policy allows scripts only from the app and allowed plugins, and images only from the app or `data:`. Fonts and other assets must ship with the app.
- A plugin has the same powers as the window, and a snippet can restyle anything, including approvals. Both are off until switched on.
- The window can be as small as 480 × 320.
- It must stay responsive in large vaults. CI compares speed with the last good commit.

Terms: vault, note, turn, memo, agent, approval, review, revert, scope, plugin, snippet.

Undecided: audience beyond the maintainer, license, pricing and distribution.

## Brand Commitments

- The name is always written NOMOJI, in capitals, including in the interface.
- Copy is plain and candid: short everyday sentences that state risks outright. `docs/security.md` and `docs/plugins.md` are the model.

## Evidence on Hand

- Documentation: `docs/agents.md`, `docs/security.md`, `docs/plugins.md`, and the turn format in `docs/spec/turns.md`.
- App icons: `apps/desktop/icons/`.
- Example plugin: `web/plugins/word-count`.
- No users, testimonials, case studies or press have been recorded. Don't invent any.

## Product Principles

1. **Every agent change can be accounted for.** Show who changed what and why, and how to undo it.
2. **The person is never blocked.** Agents wait for people, not the other way round.
3. **Safety comes from rules, not from trust in a model.** Never imply that an agent will behave because it was told to.
4. **Say what is at risk before asking for consent.** Approvals and switches state what they allow.
5. **The files belong to the user.** Notes and history stay in plain files that other tools can read.

## Accessibility & Inclusion

- Target WCAG 2.2 AA.
- Every action can be found and run from the keyboard.
- Canvas content, such as the graph, needs a keyboard and screen reader equivalent. Meaning never depends on color alone.
- Respect reduced motion.
