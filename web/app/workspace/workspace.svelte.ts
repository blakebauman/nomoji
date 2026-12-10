import type { Link, LinkSuggestion } from "@nomoji/editor";
import {
  type AgentSettings,
  commands,
  type EntryInfo,
  events,
  type IpcError,
  type OpenProgress,
  type RevertInfo,
  type RevertResolution,
  type TurnInfo,
  type VaultInfo,
} from "@nomoji/ipc";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { tick } from "svelte";
import { Agents } from "../features/agents/agents.svelte";
import { search } from "../features/quick-switcher/search";
import { Buffer } from "./buffer.svelte";
import { basename, join, normalize, parent, rebase, title, unusedPath, within } from "./paths";

type Result<T> = { status: "ok"; data: T } | { status: "error"; error: IpcError };

const UNSAVED = "Some changes couldn't be saved, so the vault is still open.";

const MAX_SUGGESTIONS = 20;

/** A question about the links that a move would break. */
export interface LinkPrompt {
  from: string;
  links: number;
  notes: number;
  /** Whether to update them. `null` cancels the move. */
  answer: (update: boolean | null) => void;
}

/** What is shown in place of the active note. An agent without an id is a new one. */
export type View = { turn: string } | { agent: string | null };

export type DetailsPane = "backlinks" | "history";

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
  #activePath = $state<string | null>(null);
  viewing = $state.raw<View | null>(null);
  /** Goes up whenever the history or what has been reviewed may have changed. */
  historyVersion = $state(0);
  /** Agents' turns to review, newest first. */
  unreviewed = $state.raw<TurnInfo[]>([]);
  /** What is shown beside the note, if anything. */
  details = $state<DetailsPane | null>(innerWidth >= 1000 ? "backlinks" : null);
  error = $state<string | null>(null);
  linkPrompt = $state.raw<LinkPrompt | null>(null);
  /** Goes up whenever searches, backlinks and tags may have changed. */
  indexVersion = $state(0);
  readonly agents = new Agents();
  active = $derived(this.tabs.find((tab) => tab.path === this.activePath));
  /** Whether the user has been warned that closing loses changes. */
  #closeAnyway = false;
  #focusEditor = new Set<(line?: number) => void>();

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
      events.indexChanged.listen(() => {
        this.indexVersion++;
      }),
      events.historyChanged.listen(() => {
        this.historyVersion++;
        this.#listUnreviewed();
        this.agents.refresh();
      }),
      events.agentsChanged.listen(() => this.agents.refresh()),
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

  get activePath() {
    return this.#activePath;
  }

  /** Also shows the note, if something was in its place. */
  set activePath(path: string | null) {
    this.#activePath = path;
    this.viewing = null;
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
    this.#listUnreviewed();
    this.agents.refresh();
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
    this.unreviewed = [];
    this.agents.clear();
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

  /**
   * Calls `listener` when the active note should take the keyboard, with the line to go to if there
   * is one. Returns a way to stop.
   */
  onFocusEditor(listener: (line?: number) => void): () => void {
    this.#focusEditor.add(listener);
    return () => this.#focusEditor.delete(listener);
  }

  async focusEditor(line?: number) {
    await tick();
    for (const listener of this.#focusEditor) listener(line);
  }

  /** Opens what a link in the note at `from` leads to, creating it if need be. */
  async followLink(from: string, { target, wiki }: Link) {
    const result = await this.#run(commands.resolveLink(from, target, wiki));
    if (result === undefined) return;
    if (result) {
      await this.openNote(result.path);
      if (this.activePath === result.path) await this.focusEditor(result.line ?? undefined);
      return;
    }
    const name = target.replace(/#.*$/, "").trim();
    const path = /\.md$/i.test(name) ? name : `${name}.md`;
    const relative = !wiki || /^\.{1,2}\//.test(path);
    const created = relative && !path.startsWith("/") ? join(parent(from), path) : path;
    if (await this.createNoteAt(normalize(created))) await this.focusEditor();
  }

  /** Notes to suggest linking to. */
  suggestLinks(query: string): LinkSuggestion[] {
    const files = this.entries.filter((entry) => !entry.folder).map((entry) => entry.path);
    const count = new Map<string, number>();
    for (const path of files) {
      const name = basename(path).toLowerCase();
      count.set(name, (count.get(name) ?? 0) + 1);
    }
    const notes = files.filter((path) => /\.md$/i.test(path));
    return search(notes, query, MAX_SUGGESTIONS).map((path) => {
      const unique = count.get(basename(path).toLowerCase()) === 1;
      const target = unique ? title(path) : path.replace(/\.md$/i, "");
      return { title: title(path), detail: parent(path), target };
    });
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
    // The links to count may not be saved yet.
    await this.saveAll();
    const broken = await this.#run(commands.linksToUpdate(from, to));
    if (!broken) return false;
    const update = broken.links > 0 ? await this.#askAboutLinks({ from, ...broken }) : false;
    if (update === null) return false;
    const others = update ? this.tabs.filter((tab) => !within(from, tab.path)) : [];
    return this.#settled(from, others, async () => {
      const skipped = await this.#run(commands.moveEntry(from, to, update));
      if (!skipped) return false;
      for (const tab of this.tabs) tab.path = rebase(tab.path, from, to);
      if (this.activePath !== null) this.activePath = rebase(this.activePath, from, to);
      if (update) await Promise.all(this.tabs.map((tab) => tab.diskChanged()));
      await this.refresh();
      if (skipped.length) {
        const names = skipped.map(title).join(", ");
        this.error = `Links in ${names} weren't updated, because another program changed them.`;
      }
      return true;
    });
  }

  #askAboutLinks(question: Omit<LinkPrompt, "answer">): Promise<boolean | null> {
    return new Promise((resolve) => {
      const answer = (update: boolean | null) => {
        this.linkPrompt = null;
        resolve(update);
      };
      this.linkPrompt = { ...question, answer };
    });
  }

  async trash(path: string): Promise<boolean> {
    return this.#settled(path, [], async () => {
      if ((await this.#run(commands.trashEntry(path))) === undefined) return false;
      this.#removeTabs((tab) => within(path, tab.path));
      await this.refresh();
      return true;
    });
  }

  /**
   * Runs `action` with the notes at or under `path` saved and not being written. Does the same for
   * `others` if it can.
   */
  async #settled(path: string, others: Buffer[], action: () => Promise<boolean>): Promise<boolean> {
    const tabs = this.tabs.filter((tab) => within(path, tab.path));
    try {
      for (const tab of tabs) {
        if (await tab.hold()) continue;
        this.activePath = tab.path;
        this.error = `${basename(tab.path)} has changes that couldn't be saved.`;
        return false;
      }
      for (const tab of others) await tab.hold();
      return await action();
    } finally {
      for (const tab of [...tabs, ...others]) tab.release();
    }
  }

  #paths() {
    return this.entries.map((entry) => entry.path);
  }

  async #listUnreviewed() {
    const { vault } = this;
    const result = await commands.unreviewedTurns();
    if (this.vault !== vault) return;
    if (result.status === "ok") this.unreviewed = result.data;
    else if (result.error.kind !== "noVault") this.error = result.error.message;
  }

  showTurn(id: string) {
    this.viewing = { turn: id };
  }

  /** The turn that is shown, if any. */
  get viewedTurn(): string | null {
    return this.viewing && "turn" in this.viewing ? this.viewing.turn : null;
  }

  /** Shows an agent, or with `null`, what it takes to add one. */
  showAgent(id: string | null) {
    this.viewing = { agent: id };
  }

  /** Goes back to the active note. */
  hideView() {
    this.viewing = null;
    this.focusEditor();
  }

  async saveAgent(agent: AgentSettings, isNew: boolean): Promise<boolean> {
    if ((await this.#run(commands.saveAgent(agent, isNew))) === undefined) return false;
    await this.agents.refresh();
    return true;
  }

  async removeAgent(id: string): Promise<boolean> {
    return (await this.#run(commands.removeAgent(id))) !== undefined;
  }

  connectAgent(id: string) {
    return this.#run(commands.connectAgent(id));
  }

  disconnectAgent(id: string) {
    return this.#run(commands.disconnectAgent(id));
  }

  /** Returns whether it was saved. */
  async saveKey(agent: string, key: string): Promise<boolean> {
    const lasts = await this.#run(commands.saveKey(agent, key));
    if (lasts === false) {
      this.error = "The system's keychain isn't available, so the key lasts until NOMOJI closes.";
    }
    return lasts !== undefined;
  }

  removeKey(agent: string) {
    return this.#run(commands.removeKey(agent));
  }

  /** Has an agent do something. Returns whether it began. */
  async runAgent(id: string, intent: string): Promise<boolean> {
    // It reads what is on the disk.
    await this.saveAll();
    return (await this.#run(commands.runAgent(id, intent))) !== undefined;
  }

  stopAgent(id: string) {
    return this.#run(commands.stopAgent(id));
  }

  approve(ticket: number, all: boolean) {
    return this.#run(commands.approve(ticket, all));
  }

  deny(ticket: number) {
    return this.#run(commands.deny(ticket, ""));
  }

  async acceptTurn(id: string) {
    await this.#run(commands.acceptTurn(id));
  }

  /** Says what an agent should do next. Returns whether that worked. */
  async replyTo(id: string, reply: string): Promise<boolean> {
    return (await this.#run(commands.replyToTurn(id, reply))) !== undefined;
  }

  /** What reverting a turn would do. `again` keeps showing the error from the last attempt. */
  async planRevert(id: string, again = false): Promise<RevertInfo | undefined> {
    const { error } = this;
    await this.saveAll();
    const plan = await this.#run(commands.planRevert(id));
    if (again && plan) this.error = error;
    return plan;
  }

  /** Reverts a turn as planned. Returns whether that worked. */
  async revert(
    id: string,
    plan: RevertInfo,
    resolutions: Map<string, RevertResolution>,
  ): Promise<boolean> {
    const { tabs } = this;
    try {
      for (const tab of tabs) {
        if (await tab.hold()) continue;
        this.error = `${basename(tab.path)} has changes that couldn't be saved.`;
        return false;
      }
      const files = plan.files.map(({ path, current }) => {
        return { path, current, resolution: resolutions.get(path) ?? null };
      });
      const skipped = await this.#run(commands.revertTurn(id, files));
      if (!skipped) return false;
      for (const { path, current, action } of plan.files) {
        const moved = action.kind === "restore" || action.kind === "conflict" ? action.to : path;
        const kept = resolutions.get(path)?.kind === "keep";
        if (moved === path || current === null || kept || skipped.includes(moved)) continue;
        for (const tab of tabs) if (tab.path === path) tab.path = moved;
        if (this.#activePath === path) this.#activePath = moved;
      }
      await this.refresh();
      if (skipped.length) {
        const names = skipped.map(title).join(", ");
        this.error = `${names} couldn't be reverted. Try again to finish.`;
      }
      return true;
    } finally {
      for (const tab of tabs) tab.release();
      await Promise.all(tabs.map((tab) => tab.diskChanged()));
    }
  }

  #removeTabs(remove: (tab: Buffer) => boolean) {
    const index = this.tabs.findIndex((tab) => tab.path === this.activePath);
    const before = this.tabs.slice(0, Math.max(0, index)).filter((tab) => !remove(tab)).length;
    this.tabs = this.tabs.filter((tab) => !remove(tab));
    if (!this.tabs.some((tab) => tab.path === this.activePath)) {
      // The neighbor that takes its place, or the last tab.
      const { viewing } = this;
      this.activePath = (this.tabs[before] ?? this.tabs.at(-1))?.path ?? null;
      this.viewing = viewing;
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
