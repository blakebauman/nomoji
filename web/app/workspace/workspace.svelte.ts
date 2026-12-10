import {
  commands,
  type EntryInfo,
  events,
  type IpcError,
  type NoteContent,
  type VaultInfo,
} from "@nomoji/ipc";
import { rebase, unusedPath, within } from "./paths";

type Result<T> = { status: "ok"; data: T } | { status: "error"; error: IpcError };

export interface Tab extends NoteContent {
  path: string;
}

/** The open vault and everything the window shows of it. */
export class Workspace {
  ready = $state(false);
  vault = $state.raw<VaultInfo | null>(null);
  entries = $state.raw<EntryInfo[]>([]);
  tabs = $state<Tab[]>([]);
  activePath = $state<string | null>(null);
  error = $state<string | null>(null);

  /** Connects to the core. Returns a function that disconnects. */
  start(): () => void {
    const listeners = [
      events.vaultChanged.listen(({ payload }) => this.#changedOutside(payload.paths)),
      events.syncFailed.listen(({ payload }) => {
        this.error = `Couldn't check the vault for changes: ${payload.message}`;
      }),
    ];
    this.#begin();
    return () => {
      for (const listener of listeners) listener.then((stop) => stop());
    };
  }

  async #begin() {
    const vault = await commands.currentVault();
    if (vault) await this.#show(vault);
    this.ready = true;
  }

  async pickVault() {
    const vault = await this.#run(commands.pickVault());
    if (vault) await this.#show(vault);
  }

  async #show(vault: VaultInfo) {
    this.tabs = [];
    this.activePath = null;
    this.entries = [];
    this.vault = vault;
    await this.refresh();
  }

  async refresh() {
    const entries = await this.#run(commands.listEntries());
    if (entries) this.entries = entries;
  }

  async openNote(path: string) {
    if (!this.tabs.some((tab) => tab.path === path)) {
      const note = await this.#run(commands.openNote(path));
      if (!note) return;
      // A second click may have opened it meanwhile.
      if (!this.tabs.some((tab) => tab.path === path)) this.tabs.push({ path, ...note });
    }
    this.activePath = path;
  }

  async closeTab(path: string) {
    this.#removeTabs((tab) => tab.path === path);
    await this.#run(commands.closeNote(path));
  }

  /** Activates the tab `step` places along, wrapping around. */
  cycleTabs(step: number) {
    const index = this.tabs.findIndex((tab) => tab.path === this.activePath);
    const next = this.tabs[(index + step + this.tabs.length) % this.tabs.length];
    if (next) this.activePath = next.path;
  }

  /** Creates and opens an empty note. Returns its path. */
  async createNote(folder: string): Promise<string | undefined> {
    const path = unusedPath(this.#paths(), folder, "Untitled", ".md");
    if ((await this.#run(commands.createNote(path))) === undefined) return;
    await this.refresh();
    await this.openNote(path);
    return path;
  }

  async createFolder(folder: string): Promise<string | undefined> {
    const path = unusedPath(this.#paths(), folder, "New folder");
    if ((await this.#run(commands.createFolder(path))) === undefined) return;
    await this.refresh();
    return path;
  }

  /** Returns whether it moved. */
  async move(from: string, to: string): Promise<boolean> {
    if ((await this.#run(commands.moveEntry(from, to))) === undefined) return false;
    for (const tab of this.tabs) tab.path = rebase(tab.path, from, to);
    if (this.activePath !== null) this.activePath = rebase(this.activePath, from, to);
    await this.refresh();
    return true;
  }

  async trash(path: string): Promise<boolean> {
    if ((await this.#run(commands.trashEntry(path))) === undefined) return false;
    this.#removeTabs((tab) => within(path, tab.path));
    await this.refresh();
    return true;
  }

  #paths() {
    return this.entries.map((entry) => entry.path);
  }

  #removeTabs(remove: (tab: Tab) => boolean) {
    const index = this.tabs.findIndex((tab) => tab.path === this.activePath);
    const before = this.tabs.slice(0, Math.max(0, index)).filter((tab) => !remove(tab)).length;
    this.tabs = this.tabs.filter((tab) => !remove(tab));
    if (!this.tabs.some((tab) => tab.path === this.activePath)) {
      // The neighbor that takes its place, or the last tab.
      this.activePath = (this.tabs[before] ?? this.tabs.at(-1))?.path ?? null;
    }
  }

  async #changedOutside(paths: string[]) {
    const changed = new Set(paths);
    await this.refresh();
    for (const tab of this.tabs.filter((tab) => changed.has(tab.path))) {
      const result = await commands.openNote(tab.path);
      if (result.status === "ok") Object.assign(tab, result.data);
      else this.#removeTabs((other) => other.path === tab.path);
    }
  }

  /** The result of a command, or `undefined` after reporting why it failed. */
  async #run<T>(command: Promise<Result<T>>): Promise<T | undefined> {
    try {
      const result = await command;
      if (result.status === "ok") {
        this.error = null;
        return result.data;
      }
      this.error = result.error.message;
    } catch (error) {
      this.error = error instanceof Error ? error.message : String(error);
    }
  }
}
