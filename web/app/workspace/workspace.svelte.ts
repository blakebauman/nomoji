import {
  commands,
  type EntryInfo,
  events,
  type IpcError,
  type OpenProgress,
  type VaultInfo,
} from "@nomoji/ipc";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { tick } from "svelte";
import { Buffer } from "./buffer.svelte";
import { basename, rebase, unusedPath, within } from "./paths";

type Result<T> = { status: "ok"; data: T } | { status: "error"; error: IpcError };

const UNSAVED = "Some changes couldn't be saved, so the vault is still open.";

/** The open vault and everything the window shows of it. */
export class Workspace {
  ready = $state(false);
  /** The folder being opened, and how far that has got once it is known. */
  opening = $state.raw<{ path: string; progress?: OpenProgress } | null>(null);
  /** A folder with so many files that opening it needs the user's confirmation. */
  largeFolder = $state.raw<string | null>(null);
  vault = $state.raw<VaultInfo | null>(null);
  /** Other vaults opened lately, newest first. */
  recentVaults = $state.raw<VaultInfo[]>([]);
  entries = $state.raw<EntryInfo[]>([]);
  tabs = $state<Buffer[]>([]);
  activePath = $state<string | null>(null);
  error = $state<string | null>(null);
  active = $derived(this.tabs.find((tab) => tab.path === this.activePath));
  /** Whether the user has been warned that closing loses changes. */
  #closeAnyway = false;
  #focusEditor = new Set<() => void>();

  /** Connects to the core. Returns a function that disconnects. */
  start(): () => void {
    const listeners = [
      events.vaultChanged.listen(({ payload }) => this.#changedOutside(payload.paths)),
      events.syncFailed.listen(({ payload }) => {
        this.error = `Couldn't check the vault for changes: ${payload.message}`;
      }),
      events.openProgress.listen(({ payload }) => {
        if (this.opening) this.opening = { ...this.opening, progress: payload };
      }),
      getCurrentWindow().onCloseRequested(async (event) => {
        await this.saveAll();
        // Text kept as a draft comes back with the vault.
        if (this.tabs.every((tab) => tab.safe) || this.#closeAnyway) return;
        event.preventDefault();
        this.#closeAnyway = true;
        this.error = "Some changes couldn't be saved. Close again to discard them.";
      }),
    ];
    this.#begin();
    return () => {
      for (const listener of listeners) listener.then((stop) => stop());
    };
  }

  async #begin() {
    try {
      const vault = await commands.currentVault();
      if (vault) {
        await this.#show(vault);
      } else {
        await this.#listRecent();
        const [last] = this.recentVaults;
        if (last) await this.openVault(last.path, false);
      }
    } catch (error) {
      this.error = error instanceof Error ? error.message : String(error);
    }
    this.ready = true;
  }

  async pickVault() {
    try {
      const path = await commands.pickFolder();
      if (path !== null) await this.openVault(path, false);
    } catch (error) {
      this.error = error instanceof Error ? error.message : String(error);
    }
  }

  /** Opens a folder. One with a lot of files is put in `largeFolder` instead, unless allowed. */
  async openVault(path: string, allowLarge: boolean) {
    this.error = null;
    this.largeFolder = null;
    if (path === this.vault?.path) return;
    this.opening = { path };
    try {
      // Let the editors go first, so that nothing can be typed after saving.
      await tick();
      if (!(await this.saveAll())) {
        this.error = UNSAVED;
        return;
      }
      const result = await commands.openVault(path, allowLarge);
      if (result.status === "ok") await this.#show(result.data);
      else if (result.error.kind === "largeFolder") this.largeFolder = path;
      else if (result.error.kind !== "cancelled") this.error = result.error.message;
      // Opening closes the last vault before it can fail.
      if (result.status === "error" && this.vault && !(await commands.currentVault())) {
        this.#clear(null);
        await this.#listRecent();
      }
    } catch (error) {
      this.error = error instanceof Error ? error.message : String(error);
    } finally {
      this.opening = null;
    }
  }

  /** Goes back to choosing a vault, unless something can't be saved. */
  async closeVault() {
    const { vault } = this;
    // Let the editors go first, so that nothing can be typed after saving.
    this.vault = null;
    await tick();
    if (!(await this.saveAll())) {
      this.vault = vault;
      this.error = UNSAVED;
      return;
    }
    await commands.closeVault();
    this.#clear(null);
    await this.#listRecent();
    this.error = null;
  }

  cancelOpen() {
    return commands.cancelOpen();
  }

  async #show(vault: VaultInfo) {
    this.#clear(vault);
    await this.refresh();
    await this.#restoreDrafts();
    await this.#listRecent();
  }

  async #restoreDrafts() {
    for (const { path, content } of (await this.#run(commands.drafts())) ?? []) {
      const note = await commands.openNote(path);
      if (note.status === "error" && note.error.kind !== "notFound") {
        this.error = `${basename(path)} has unsaved changes, but couldn't be opened: ${note.error.message}`;
      } else if (note.status === "ok" && note.data.content === content) {
        await this.#run(commands.removeDraft(path));
      } else {
        const onDisk = note.status === "ok" ? note.data : null;
        this.#addTab(Buffer.restore(commands, path, content, onDisk));
        this.activePath ??= path;
      }
    }
  }

  #addTab(tab: Buffer) {
    tab.onGone = () => this.#removeTabs((other) => other === tab);
    this.tabs.push(tab);
  }

  #clear(vault: VaultInfo | null) {
    this.tabs = [];
    this.activePath = null;
    this.entries = [];
    this.vault = vault;
  }

  async #listRecent() {
    const vaults = await commands.recentVaults();
    this.recentVaults = vaults.filter(({ path }) => path !== this.vault?.path);
  }

  async refresh() {
    const entries = await this.#run(commands.listEntries());
    if (entries) this.entries = entries;
  }

  /** Calls `listener` when the active note should take the keyboard. Returns a way to stop. */
  onFocusEditor(listener: () => void): () => void {
    this.#focusEditor.add(listener);
    return () => this.#focusEditor.delete(listener);
  }

  async focusEditor() {
    await tick();
    for (const listener of this.#focusEditor) listener();
  }

  /** Saves every note. Returns whether nothing is left unsaved. */
  async saveAll(): Promise<boolean> {
    const saved = await Promise.all(this.tabs.map((tab) => tab.flush()));
    return saved.every(Boolean);
  }

  async openNote(path: string) {
    if (!this.tabs.some((tab) => tab.path === path)) {
      const note = await this.#run(commands.openNote(path));
      if (!note) return;
      // A second click may have opened it meanwhile.
      if (!this.tabs.some((tab) => tab.path === path)) {
        this.#addTab(new Buffer(commands, path, note));
      }
    }
    this.activePath = path;
  }

  async closeTab(path: string) {
    const tab = this.tabs.find((tab) => tab.path === path);
    if (tab && !(await tab.flush())) {
      // It is showing why.
      this.activePath = path;
      return;
    }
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
  createNote(folder: string): Promise<string | undefined> {
    return this.createNoteAt(unusedPath(this.#paths(), folder, "Untitled", ".md"));
  }

  async createNoteAt(path: string): Promise<string | undefined> {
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
    return this.#settled(from, async () => {
      if ((await this.#run(commands.moveEntry(from, to))) === undefined) return false;
      for (const tab of this.tabs) tab.path = rebase(tab.path, from, to);
      if (this.activePath !== null) this.activePath = rebase(this.activePath, from, to);
      await this.refresh();
      return true;
    });
  }

  async trash(path: string): Promise<boolean> {
    return this.#settled(path, async () => {
      if ((await this.#run(commands.trashEntry(path))) === undefined) return false;
      this.#removeTabs((tab) => within(path, tab.path));
      await this.refresh();
      return true;
    });
  }

  /** Runs `action` with the notes at or under `path` saved and not being written. */
  async #settled(path: string, action: () => Promise<boolean>): Promise<boolean> {
    const tabs = this.tabs.filter((tab) => within(path, tab.path));
    try {
      for (const tab of tabs) {
        if (await tab.hold()) continue;
        this.activePath = tab.path;
        this.error = `${basename(tab.path)} has changes that couldn't be saved.`;
        return false;
      }
      return await action();
    } finally {
      for (const tab of tabs) tab.release();
    }
  }

  #paths() {
    return this.entries.map((entry) => entry.path);
  }

  #removeTabs(remove: (tab: Buffer) => boolean) {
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
    for (const tab of this.tabs.filter((tab) => changed.has(tab.path))) tab.diskChanged();
  }

  /** The result of a command, or `undefined` after reporting why it failed. */
  async #run<T>(command: Promise<Result<T>>): Promise<T | undefined> {
    try {
      const result = await command;
      if (result.status === "ok") {
        this.error = null;
        this.#closeAnyway = false;
        return result.data;
      }
      this.error = result.error.message;
    } catch (error) {
      this.error = error instanceof Error ? error.message : String(error);
    }
  }
}
