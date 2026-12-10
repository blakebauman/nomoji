import { commands, type PluginInfo, type PluginWrite } from "@nomoji/ipc";
import type { Notes, PluginApi, PluginManifest, Stop } from "@nomoji/plugin-api";
import type { Workspace } from "../workspace/workspace.svelte";
import { type Additions, StatusText } from "./additions.svelte";
import { type Plugins, type Running, toolName, unwrap } from "./plugins.svelte";
import { watchNotes } from "./watch.svelte";

type CodeMirror = typeof import("@nomoji/editor/codemirror");

const TOOL = /^[a-z0-9]+(_[a-z0-9]+)*$/;
const MAX_TOOL_NAME = 64;

function manifestOf({ id, name, version, description }: PluginInfo): PluginManifest {
  return { id, name, version, description, apiVersion: 1 };
}

/** What a plugin can use. */
export function createApi(
  plugins: Plugins,
  running: Running,
  workspace: Workspace,
  codemirror: CodeMirror,
): PluginApi {
  const { info } = running;

  function check() {
    if (!running.alive) throw new Error("This plugin has stopped.");
  }

  /** Has `undo` done when the plugin stops, unless it does that before. */
  function keep(undo: Stop): Stop {
    const stop = () => {
      if (running.stops.delete(stop)) undo();
    };
    running.stops.add(stop);
    return stop;
  }

  function add<T>(to: Additions<T>, item: T): Stop {
    check();
    return keep(to.add(info.id, item));
  }

  function listen(start: () => Stop): Stop {
    check();
    return keep(start());
  }

  /** Makes some of the plugin's code safe to call. */
  function guarded<A extends unknown[], R>(action: (...given: A) => R) {
    return (...given: A): R | undefined => plugins.guard(running, () => action(...given));
  }

  /** As `guarded`, for what shows something and may return a way to stop. */
  function shown<A extends unknown[]>(action: (...given: A) => unknown) {
    return (...given: A): Stop | undefined => {
      const stop = plugins.guard(running, () => action(...given));
      return typeof stop === "function" ? guarded(() => void stop()) : undefined;
    };
  }

  const { autocomplete, commands: editing, language, state, view } = codemirror;

  return {
    version: 1,
    manifest: manifestOf(info),
    commands: {
      add: (command) => {
        const { when } = command;
        return add(plugins.commands, {
          ...command,
          run: guarded(() => command.run()),
          // Asked often, so this doesn't report what goes wrong.
          when: () => {
            try {
              return when?.() ?? true;
            } catch {
              return false;
            }
          },
        });
      },
    },
    ribbon: {
      add: (button) => add(plugins.ribbon, { ...button, run: guarded(() => button.run()) }),
    },
    statusBar: {
      add({ text, run }) {
        check();
        const click = run && guarded(() => run());
        const item = new StatusText(text, click);
        return {
          set(text) {
            item.text = text;
          },
          remove: add(plugins.status, item),
        };
      },
    },
    sidebar: {
      add: (view) =>
        add(plugins.views, { ...view, show: shown((element: HTMLElement) => view.show(element)) }),
    },
    settings: {
      add: (tab) =>
        add(plugins.tabs, { ...tab, show: shown((element: HTMLElement) => tab.show(element)) }),
    },
    editor: {
      extend: (extension) => add(plugins.extensions, codemirror.checkExtension(extension)),
      drawCode: (language, draw) =>
        add(plugins.drawers, { language: language.toLowerCase(), draw: shown(draw) }),
      process: (processor) =>
        add(plugins.processors, (element, kind, path) => {
          plugins.guard(running, () => processor(element, kind, path));
        }),
      codemirror: { autocomplete, commands: editing, language, state, view },
    },
    notes: createNotes(workspace, info.id, check, listen, guarded),
    data: {
      async load() {
        check();
        const json = unwrap(await commands.pluginData(info.id));
        return json === null ? undefined : JSON.parse(json);
      },
      async save(value) {
        check();
        const json = JSON.stringify(value);
        if (json === undefined) throw new Error("JSON can't hold this.");
        unwrap(await commands.savePluginData(info.id, json));
      },
    },
    agents: {
      addTool(tool) {
        const full = toolName(info.id, tool.name);
        if (!TOOL.test(tool.name) || full.length > MAX_TOOL_NAME) {
          throw new Error(`Not a name for a tool: ${tool.name}`);
        }
        if (tool.arguments.type !== "object") {
          throw new Error(`The arguments of ${tool.name} must be an object.`);
        }
        if (plugins.tools.all.some((other) => toolName(other.plugin, other.item.name) === full)) {
          throw new Error(`There already is a tool called ${tool.name}.`);
        }
        return add(plugins.tools, tool);
      },
    },
  };
}

function createNotes(
  workspace: Workspace,
  id: string,
  check: () => void,
  listen: (listen: () => Stop) => Stop,
  guarded: <A extends unknown[], R>(action: (...given: A) => R) => (...given: A) => R | undefined,
): Notes {
  const active = () => {
    const note = workspace.active;
    return note && { path: note.path, text: note.text };
  };

  async function read(path: string) {
    check();
    return unwrap(await commands.readNote(path));
  }

  return {
    list: () => workspace.entries.filter(({ folder }) => !folder).map(({ path }) => path),
    active,
    onActive: (listener) =>
      listen(() =>
        watchNotes(
          workspace,
          guarded(() => listener(active())),
        ),
      ),
    onChange: (listener) => listen(() => workspace.onNotesChanged(guarded(() => listener()))),
    read: async (path) => (await read(path)).content,
    async search(query) {
      check();
      const { notes } = unwrap(await commands.search(query));
      return notes.map(({ path }) => path);
    },
    async open(path) {
      check();
      await workspace.openNote(path);
    },
    async change({ scope, intent, memo }, make) {
      check();
      // It works on what is on the disk.
      await workspace.saveAll();
      const turn = unwrap(await commands.beginPluginTurn(id, [...scope], intent));
      const write = async (write: PluginWrite) => {
        check();
        const result = await workspace.changeOpen(write, () =>
          commands.writeAsPlugin(id, turn, write),
        );
        unwrap(result);
      };
      try {
        const result = await make({
          create: (path, content) => write({ kind: "create", path, content }),
          async edit(path, change) {
            // What the user has typed counts too.
            await workspace.saveAll();
            const { content, hash } = await read(path);
            await write({ kind: "edit", path, expected: hash, content: change(content) });
          },
          move: (from, to) => write({ kind: "move", from, to }),
          delete: (path) => write({ kind: "delete", path }),
        });
        unwrap(await commands.endPluginTurn(id, turn, memo ?? intent, null));
        return result;
      } catch (error) {
        const why = error instanceof Error ? error.message : String(error);
        // What went wrong first is what to report.
        await commands.endPluginTurn(id, turn, null, why);
        throw error;
      }
    },
  };
}
