import type { DrawCode, DrawnKind, Extension } from "@nomoji/editor";
import { commands, events, type IpcError, type PluginInfo } from "@nomoji/ipc";
import type {
  Command,
  Plugin,
  Processor,
  RibbonButton,
  SettingsTab,
  SidebarView,
  Tool,
} from "@nomoji/plugin-api";
import { untrack } from "svelte";
import type { Workspace } from "../workspace/workspace.svelte";
import { Additions, type StatusText } from "./additions.svelte";
import { createApi } from "./api";

/** How long a plugin may take to start. */
const PATIENCE = 10_000;

/** Which plugin was starting. It is still there if that stopped the app from working. */
const STARTING = "plugin-starting";

/** A plugin that has been switched on. */
export interface Running {
  readonly info: PluginInfo;
  readonly url: string;
  /** Takes back what it added. */
  readonly stops: Set<() => void>;
  plugin: Plugin | null;
  alive: boolean;
}

/** The plugins of the open vault, and all that they add to the app. */
export class Plugins {
  list = $state.raw<PluginInfo[]>([]);
  /** Why those that failed to start did, by id. */
  failures = $state.raw<Record<string, string>>({});
  readonly commands = new Additions<Command>();
  readonly ribbon = new Additions<RibbonButton>();
  readonly status = new Additions<StatusText>();
  readonly views = new Additions<SidebarView>();
  readonly tabs = new Additions<SettingsTab>();
  readonly extensions = new Additions<Extension>();
  readonly drawers = new Additions<{ language: string; draw: DrawCode }>();
  readonly processors = new Additions<Processor>();
  readonly tools = new Additions<Tool>();
  readonly #workspace: Workspace;
  readonly #running = new Map<string, Running>();
  /** Goes up when a vault is opened or closed. */
  #vault = 0;
  #queue: Promise<unknown> = Promise.resolve();

  constructor(workspace: Workspace) {
    this.#workspace = workspace;
  }

  /** Connects to the core. Returns a function that disconnects. */
  listen(): () => void {
    const listening = events.pluginCalled.listen(({ payload }) => this.#call(payload));
    return () => {
      listening.then((stop) => stop());
    };
  }

  /** Reads the vault's plugins again. Starts those that are on, and stops the others. */
  load(): Promise<void> {
    const vault = this.#vault;
    const loaded = this.#queue.then(() => this.#load(vault));
    this.#queue = loaded.catch((error) => {
      this.#workspace.error = messageOf(error);
    });
    return loaded;
  }

  async #load(vault: number) {
    const crashed = localStorage.getItem(STARTING);
    if (crashed !== null) {
      localStorage.removeItem(STARTING);
      const { vault: where, id } = JSON.parse(crashed);
      if (where === this.#workspace.vault?.path) {
        await commands.allowPlugin(id, null);
        this.#workspace.error = `NOMOJI stopped while the plugin ${id} was starting, so it's off now.`;
      }
    }
    const result = await commands.plugins();
    if (vault !== this.#vault) return;
    if (result.status === "error") throw new Error(result.error.message);
    this.list = result.data;
    for (const running of [...this.#running.values()]) {
      const { state } = this.list.find(({ id }) => id === running.info.id) ?? {};
      if (state?.kind !== "on" || state.url !== running.url) this.#stop(running);
    }
    for (const info of this.list) {
      if (info.state.kind !== "on" || this.#running.has(info.id)) continue;
      await this.#start(info, info.state.url);
      if (vault !== this.#vault) return;
    }
  }

  /** Lets a plugin run as it is now, or no longer. */
  async allow({ id, hash }: PluginInfo, on: boolean) {
    const { [id]: _, ...failures } = this.failures;
    this.failures = failures;
    const result = await commands.allowPlugin(id, on ? hash : null);
    if (result.status === "error") this.#workspace.error = result.error.message;
    await this.load().catch(() => {});
  }

  /** Stops them all. */
  clear() {
    this.#vault++;
    for (const running of [...this.#running.values()]) this.#stop(running);
    this.list = [];
    this.failures = {};
  }

  async #start(info: PluginInfo, url: string) {
    const running: Running = { info, url, stops: new Set(), plugin: null, alive: true };
    this.#running.set(info.id, running);
    const vault = this.#workspace.vault?.path;
    localStorage.setItem(STARTING, JSON.stringify({ vault, id: info.id }));
    let timer: ReturnType<typeof setTimeout> | undefined;
    const late = new Promise<never>((_, reject) => {
      timer = setTimeout(() => reject(new Error("it took too long to start")), PATIENCE);
    });
    try {
      await Promise.race([this.#run(running), late]);
    } catch (error) {
      if (running.alive) {
        this.failures = { ...this.failures, [info.id]: messageOf(error) };
        this.#report(running, error);
      }
      this.#stop(running);
    } finally {
      clearTimeout(timer);
      localStorage.removeItem(STARTING);
    }
  }

  async #run(running: Running) {
    const [module, codemirror] = await Promise.all([
      import(/* @vite-ignore */ running.url),
      import("@nomoji/editor/codemirror"),
    ]);
    if (!running.alive) return;
    const plugin: unknown = module.default;
    if (!isPlugin(plugin)) throw new Error("its main.js doesn't export a plugin");
    running.plugin = plugin;
    await plugin.start(createApi(this, running, this.#workspace, codemirror));
  }

  #stop(running: Running) {
    if (!running.alive) return;
    running.alive = false;
    if (this.#running.get(running.info.id) === running) this.#running.delete(running.info.id);
    this.guard(running, () => running.plugin?.stop?.());
    for (const stop of [...running.stops]) this.guard(running, stop);
    running.stops.clear();
  }

  /** Runs some of a plugin's code, and shows the user whatever goes wrong. */
  guard<T>(running: Running, action: () => T): T | undefined {
    try {
      const result = action();
      if (result instanceof Promise) result.catch((error) => this.#report(running, error));
      return result;
    } catch (error) {
      this.#report(running, error);
    }
  }

  #report({ info }: Running, error: unknown) {
    console.error(error);
    this.#workspace.error = `The plugin ${info.name} failed: ${messageOf(error)}`;
  }

  /** The name of a plugin. */
  nameOf(id: string): string {
    return this.list.find((info) => info.id === id)?.name ?? id;
  }

  drawCode(language: string): DrawCode | null {
    const found = this.drawers.all.find(({ item }) => item.language === language);
    return found?.item.draw ?? null;
  }

  /** Lets plugins change what has been drawn. */
  process(element: HTMLElement, kind: DrawnKind, path: string | null) {
    for (const { item } of untrack(() => this.processors.all)) item(element, kind, path);
  }

  /** Tells the core which tools there are. */
  async offerTools() {
    const tools = this.tools.all.map(({ plugin, item }) => ({
      name: toolName(plugin, item.name),
      description: item.description,
      arguments: JSON.stringify(item.arguments),
      readOnly: item.readOnly,
    }));
    const result = await commands.setPluginTools(tools);
    if (result.status === "error") this.#workspace.error = result.error.message;
  }

  async #call({
    call,
    agent,
    tool,
    arguments: given,
  }: {
    call: number;
    agent: string;
    tool: string;
    arguments: string;
  }) {
    const found = this.tools.all.find(({ plugin, item }) => toolName(plugin, item.name) === tool);
    try {
      if (!found) throw new Error("it was switched off");
      const result = await found.item.run(JSON.parse(given), {
        agent,
        use: async (name, args) =>
          JSON.parse(unwrap(await commands.callToolAsAgent(call, name, JSON.stringify(args)))),
      });
      await commands.finishPluginCall(call, JSON.stringify(result ?? null), null);
    } catch (error) {
      await commands.finishPluginCall(call, null, messageOf(error));
    }
  }
}

export function toolName(plugin: string, tool: string): string {
  return `${plugin}__${tool}`;
}

/** What a command gave. Throws if it failed. */
export function unwrap<T>(
  result: { status: "ok"; data: T } | { status: "error"; error: IpcError },
): T {
  if (result.status === "ok") return result.data;
  throw new Error(result.error.message);
}

function isPlugin(value: unknown): value is Plugin {
  return (
    typeof value === "object" &&
    value !== null &&
    "start" in value &&
    typeof value.start === "function"
  );
}

export function messageOf(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}
