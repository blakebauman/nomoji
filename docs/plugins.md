# Plugins

A plugin is a JavaScript module in your vault that adds to NOMOJI.

## What you trust when you switch one on

**A plugin can do whatever NOMOJI can.** It runs in NOMOJI's own window, with nothing to keep it in. It can:

- read every note, and change or delete any
- approve what agents ask for, change what they may do, and start them
- send what it finds elsewhere

The API below is how plugins are meant to work, not a limit on what they can do. A plugin can go around it, and what it then does may not say that a plugin did it. **Switch on only plugins from people you trust.**

NOMOJI does this for you:

- A plugin does nothing until you switch it on, in **Settings**. That is remembered on your computer, not in the vault, so a vault from someone else can't switch on its own plugins.
- What you allow is the plugin as it is. If any of its files change, such as when a synced vault brings an update, it is off until you allow it again.
- Agents can't add or change plugins.
- What a plugin changes through the API is in a turn, which you can review and revert.
- If NOMOJI stops working while a plugin starts, that plugin is off the next time.

## Add a plugin

1. Put its folder in `.nomoji/plugins` in the vault.
2. Open **Settings** (<kbd>⌘,</kbd> or <kbd>Ctrl+,</kbd>) and switch it on under **Plugins**.

For example, to add the one that comes with the source code, run this in `web/`:

```sh
pnpm --filter @nomoji/plugin-word-count build
mkdir -p ~/Notes/.nomoji/plugins
cp -R plugins/word-count/dist/word-count ~/Notes/.nomoji/plugins/
```

## Write a plugin

A plugin's folder has at least these two files, and at most 500 files or 20 MB:

```
.nomoji/plugins/hello/
  manifest.json
  main.js
```

`manifest.json`:

```json
{
  "id": "hello",
  "name": "Hello",
  "version": "1.0.0",
  "description": "Greets you.",
  "apiVersion": 1
}
```

`id` must be the folder's name: up to 40 lowercase letters, digits and hyphens.

`main.js` is an ES module:

```js
export default {
  start(api) {
    const status = api.statusBar.add({ text: "" });
    api.commands.add({
      id: "greet",
      name: "Greet me",
      run: () => status.set("Hello!"),
    });
  },
};
```

It can import other files in its folder by relative path. It can't import packages, so bundle those.

While you work on it, choose **Look for plugins again** in Settings after each change, and switch it on again.

### The API

[`web/plugin-api`](../web/plugin-api/src/index.ts) has the types, with what each thing does. [`web/plugins/word-count`](../web/plugins/word-count) is an example.

| Part            | What it is for                                                    |
| --------------- | ----------------------------------------------------------------- |
| `api.commands`  | Commands in the palette, with shortcuts                           |
| `api.ribbon`    | Buttons at the top of the sidebar                                 |
| `api.statusBar` | Text at the bottom of the window                                  |
| `api.sidebar`   | Views in the sidebar                                              |
| `api.settings`  | Tabs in the settings                                              |
| `api.editor`    | CodeMirror extensions, code blocks, and changes to what is drawn  |
| `api.notes`     | Reading notes, and changing them in turns                         |
| `api.data`      | Keeping data, in `.nomoji/plugin-data/<id>.json` in the vault     |
| `api.agents`    | Tools for agents                                                  |

Everything that `add` and the like return takes back what was added. When the plugin stops, NOMOJI takes back the rest. Anything that the plugin did without the API, it has to undo in `stop()`.

Icons are drawn as those of [Lucide](https://lucide.dev), which NOMOJI uses, so a path from one of them fits in.

NOMOJI's own shortcuts come before those of plugins.

### Change notes

```js
await api.notes.change(
  { scope: ["Projects/**"], intent: "Add dates", memo: "Added a date to the plan." },
  async (turn) => {
    await turn.edit("Projects/Plan.md", (text) => `2026-12-10\n\n${text}`);
  },
);
```

This is a turn of `agent:plugin:<id>` in the [history](spec/turns.md). It needs no approvals, can change up to 1000 notes, and lasts at most 10 minutes. It fails if an agent or another plugin has a turn in the same scope. Unlike an agent, a plugin can change a note that is open.

### Extend the editor

Extensions must use NOMOJI's own CodeMirror:

```js
const { EditorView } = api.editor.codemirror.view;
api.editor.extend(EditorView.theme({ ".cm-line": { letterSpacing: "0.01em" } }));
```

### Add a tool for agents

```js
api.agents.addTool({
  name: "count_lines",
  description: "Counts the lines of a note.",
  arguments: {
    type: "object",
    properties: { path: { type: "string" } },
    required: ["path"],
  },
  readOnly: true,
  async run({ path }, call) {
    const note = await call.use("read_note", { path });
    return { lines: note.content.split("\n").length };
  },
});
```

Agents see it as `hello__count_lines`, but only those whose settings say **It can use tools that plugins add**.

`call.use` uses [NOMOJI's own tools](agents.md#tools) as the agent that called, with that agent's permissions and in its turn. Use it for everything in the vault. With `api.notes`, an agent could have your plugin read or change what the agent itself may not.

### Versions

`apiVersion` is the version of the API that the plugin is written for. Within a version, things are only added. NOMOJI doesn't run plugins for a version that it doesn't have.
