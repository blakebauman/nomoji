# Mermaid diagrams

Fenced code blocks in `mermaid` show as diagrams. As with tables and math, the source shows while the cursor is in it.

## Approaches

- **Built in (chosen).** The app draws the blocks through `Host.codeBlock`, and loads Mermaid the first time, as it does KaTeX.
- **A plugin.** Each vault would have to install and allow it.
- **A sandboxed frame.** Keeps Mermaid apart from the app, but needs work for size and focus.

## Design

- **Errors** show where the diagram would be. The source is still one click away.
- **Colors** come from the theme. NOMOJI's are `oklch`, which Mermaid can't read, so they are converted. Diagrams are drawn again when the theme changes, including when the computer switches between light and dark.
- **Layout** is `dagre`, set per kind of diagram. Mermaid 12's default, ELK, can block the window for seconds.
- **Height** of the last drawing is held while it is drawn again, so that the page doesn't jump.
- **Safety.** Agents write notes too. Mermaid runs in its strict mode, links in diagrams do nothing, and each diagram is in a shadow root, so that its styles can't reach the rest of the app.
- **Plugins.** One that draws `mermaid` blocks comes before this.

## Not included

- Pan and zoom, and editing a diagram by hand.
- Diagrams in lists, quotes and callouts. NOMOJI draws only blocks at the top level.
- The ZenUML, tidy-tree and icon add-ons that VS Code includes.

## To check

The browser tests apply the window's security policy, but load the app from a development server. `pnpm check:app` checks that a diagram is drawn in the real app.
