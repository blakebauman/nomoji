import type { Format, Link, LinkSuggestion, Modes, Place } from "@nomoji/editor";
import {
  type AgentSettings,
  commands,
  type EntryInfo,
  events,
  type IpcError,
  type LayoutInfo_Serialize as LayoutInfo,
  type LayoutNode_Serialize as LayoutNode,
  type OpenProgress,
  type PluginWrite,
  type RevertInfo,
  type RevertResolution,
  type TurnInfo,
  type VaultInfo,
} from "@nomoji/ipc";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { tick } from "svelte";
import { Agents } from "../features/agents/agents.svelte";
import { Graph } from "../features/graph/graph.svelte";
import { search } from "../features/quick-switcher/search";
import { Settings } from "../features/settings/settings.svelte";
import { actorName } from "../features/turn-timeline/turn";
import { Plugins } from "../plugin-host/plugins.svelte";
import { Buffer } from "./buffer.svelte";
import { Commands } from "./commands.svelte";
import { type Layout, LEAST_PANE, makeSplit, panesIn, removePane, splitPane } from "./layout";
import {
  basename,
  distinguish,
  join,
  normalize,
  parent,
  rebase,
  title,
  unusedPath,
  within,
} from "./paths";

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

/** What is shown in place of a note. An agent without an id is a new one. */
export type View =
  | { turn: string }
  | { agent: string | null }
  | { settings: true }
  | { graph: true };

export type DetailsPane = "backlinks" | "history" | "graph";

let nextPane = 1;

/** A part of the window that shows notes. */
export class Pane {
  readonly id = nextPane++;
  tabs = $state.raw<Buffer[]>([]);
  active = $state.raw<Buffer | null>(null);
  /** What is shown in place of the active note. */
  view = $state.raw<View | null>(null);
  /** A tab that the next note opened by a click in the file list takes the place of. */
  preview = $state.raw<Buffer | null>(null);
  /** In pixels, once it is on screen. */
  width = $state(Number.POSITIVE_INFINITY);
  height = $state(Number.POSITIVE_INFINITY);
}

/** A tab that was closed, and where it was. */
interface ClosedTab {
  path: string;
  pane: Pane;
  at: number;
  place: Place | undefined;
}

/** Something to tell the user that is not a failure. */
export interface Notice {
  text: string;
  action?: { name: string; run: () => unknown };
}

/** How many closed tabs can be opened again. */
const MAX_CLOSED = 50;

/** How many notes to look at for one that another program moved. */
const MAX_FOLLOWED = 200;

/** How long the tabs show for after switching, when only the note does. */
const PEEK = 1500;

/** How long a note has to come back, as some programs take one away to replace it. */
const GONE_PAUSE = 1500;

/** How long to wait for other notes that go at the same time. */
const GONE_TOGETHER = 150;

/** How long to wait after a change before saving the layout. */
const LAYOUT_PAUSE = 500;

/** Sizes are saved as whole numbers, out of this. */
const WHOLE = 10_000;

/** The least and the most the sidebar's list can take, in pixels. */
export const SIDEBAR = { min: 160, max: 480 };
const SIDEBAR_WIDTH = "sidebarWidth";

function keptWidth(): number {
  const kept = Number(localStorage.getItem(SIDEBAR_WIDTH)) || 235;
  return Math.min(SIDEBAR.max, Math.max(SIDEBAR.min, kept));
}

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
  /** Every open note. One that is in several panes is here once. */
  tabs = $state<Buffer[]>([]);
  layout = $state.raw<Layout<Pane>>({ pane: new Pane() });
  /** The pane in use. */
  pane = $state.raw<Pane>(firstOf(this.layout));
  panes = $derived(panesIn(this.layout));
  /** A tab that is being dragged. */
  dragged = $state.raw<{ buffer: Buffer; pane: Pane } | null>(null);
  sidebar = $state(true);
  /** How notes are being written. Until the app closes. */
  modes = $state<Modes>({ focus: false, typewriter: false, source: false });
  /** In pixels. */
  sidebarWidth = $state(keptWidth());
  /** Goes up whenever the history or what has been reviewed may have changed. */
  historyVersion = $state(0);
  /** Agents' turns to review, newest first. */
  unreviewed = $state.raw<TurnInfo[]>([]);
  /** What is shown beside the note, if anything. */
  details = $state<DetailsPane | null>(null);
  /** What showed before only the note did. */
  #before = $state.raw<Pick<Workspace, "sidebar" | "details"> | null>(null);
  /** Whether only the note shows. Showing a list or the details ends it. */
  bare = $derived(this.#before !== null && !this.sidebar && this.details === null);
  /** Whether the tabs show for a moment anyway. */
  peeking = $state(false);
  #peekTimer: ReturnType<typeof setTimeout> | undefined;
  error = $state<string | null>(null);
  notice = $state.raw<Notice | null>(null);
  /** Notes that are gone, which `notice` is yet to say. */
  #gone: string[] = [];
  #goneTimer: ReturnType<typeof setTimeout> | undefined;
  /** Tabs that close soon, if their notes do not come back. */
  #leaving = new Set<Buffer>();
  /** Newest last. */
  closed = $state.raw<ClosedTab[]>([]);
  /** Where to be in a note that is about to be shown. */
  #starts: { pane: Pane; path: string; place: Place }[] = [];
  #turn: Promise<unknown> = Promise.resolve();
  /** Notes being opened to stay, by path. */
  #keeping = new Set<string>();
  #places = new Set<(pane: Pane, buffer: Buffer) => Place | undefined>();
  linkPrompt = $state.raw<LinkPrompt | null>(null);
  /** Goes up whenever searches, backlinks and tags may have changed. */
  indexVersion = $state(0);
  readonly agents = new Agents();
  readonly commands = new Commands();
  readonly graph = new Graph();
  readonly plugins = new Plugins(this);
  readonly settings = new Settings((message) => {
    this.error = message;
  });
  active = $derived(this.pane.active);
  /** Whether what some open note says is not saved. */
  unsaved = $derived(this.tabs.some((tab) => tab.unsaved));
  /** What tells open notes of the same name apart, by path. */
  folders = $derived.by(() => {
    const paths = this.tabs.map(({ path }) => path);
    const labels = distinguish(paths, this.vault?.name);
    return new Map(paths.map((path, at) => [path, labels[at] ?? ""]));
  });
  /** As `changedBy`, for open notes that have moved since. */
  #traced = $state.raw(new Map<string, string>());
  #traces = 0;
  /** Who made changes to a note that are yet to be reviewed, by path. */
  changedBy = $derived(
    new Map([
      ...this.#traced,
      ...this.unreviewed
        .toReversed()
        .flatMap(({ actor, changes }) =>
          changes
            .filter(({ kind }) => kind !== "deleted")
            .map(({ path }): [string, string] => [path, actorName(actor)]),
        ),
    ]),
  );
  /** How the window is arranged, to be saved. */
  arrangement = $derived.by<LayoutInfo>(() => {
    return {
      root: describeLayout(this.layout),
      active: this.panes.indexOf(this.pane),
      sidebar: this.bare ? (this.#before?.sidebar ?? true) : this.sidebar,
      details: this.bare ? (this.#before?.details ?? null) : this.details,
    };
  });
  /** Whether the layout is the user's, not one that is still being restored. */
  #arranged = false;
  #savedLayout = "";
  #layoutTimer: ReturnType<typeof setTimeout> | undefined;
  /** Whether the user has been warned that closing loses changes. */
  #closeAnyway = false;
  /** Goes up each time the user asks for something to be shown. */
  #asked = 0;
  /** Goes up each time the user opens a note. */
  #opened = 0;
  #notesChanged = new Set<() => void>();
  #focusEditor = new Set<(line?: number) => void>();
  #format = new Set<(format: Format) => void>();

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
        for (const listener of [...this.#notesChanged]) listener();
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
    const stopPlugins = this.plugins.listen();
    this.#begin();
    return () => {
      stopPlugins();
      for (const listener of listeners) listener.then((stop) => stop());
    };
  }

  /** The note that the pane in use shows. */
  get activePath(): string | null {
    return this.pane.active?.path ?? null;
  }

  /** Puts the note in the pane in use, where it takes the place of anything else. */
  set activePath(path: string | null) {
    this.#asked++;
    const tab = this.tabs.find((tab) => tab.path === path);
    if (tab && !this.pane.tabs.includes(tab)) this.pane.tabs = [...this.pane.tabs, tab];
    this.pane.active = tab ?? null;
    this.pane.view = null;
  }

  /** What is shown in place of a note, if anything. */
  get viewing(): View | null {
    return this.panes.find(({ view }) => view !== null)?.view ?? null;
  }

  #view(view: View) {
    this.#asked++;
    for (const pane of this.panes) pane.view = null;
    this.pane.view = view;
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
    await this.#saveLayout();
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
    await Promise.all([this.refresh(), this.settings.load(vault.path)]);
    await this.#restoreDrafts();
    await this.#restoreLayout();
    this.plugins.load().catch(() => {});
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
      }
    }
  }

  async #restoreLayout() {
    const saved = await this.#run(commands.layout());
    const notes = new Set(this.entries.filter(({ folder }) => !folder).map(({ path }) => path));
    const panes: Pane[] = [];
    const restore = async (node: LayoutNode): Promise<Layout<Pane> | null> => {
      if (node.kind === "split") {
        const children = [];
        for (const child of node.children) children.push(await restore(child));
        return makeSplit(node.vertical, children, node.sizes);
      }
      const pane = new Pane();
      panes.push(pane);
      for (const path of new Set(node.tabs)) {
        const tab = notes.has(path) || this.tabs.some((tab) => tab.path === path);
        const buffer = tab ? await this.#load(path) : undefined;
        if (buffer) pane.tabs = [...pane.tabs, buffer];
      }
      pane.active = pane.tabs.find(({ path }) => path === node.active) ?? pane.tabs[0] ?? null;
      return pane.active ? { pane } : null;
    };
    if (saved) {
      const layout = await restore(saved.root);
      if (layout) {
        this.layout = layout;
        const last = panes[saved.active];
        this.pane = last && panesIn(layout).includes(last) ? last : firstOf(layout);
      }
      this.sidebar = saved.sidebar;
      const sides = ["backlinks", "history", "graph"] as const;
      this.details = sides.find((side) => side === saved.details) ?? null;
    }
    // Drafts of notes that had no tab.
    for (const tab of this.tabs) {
      if (this.panes.some(({ tabs }) => tabs.includes(tab))) continue;
      this.pane.tabs = [...this.pane.tabs, tab];
      this.pane.active ??= tab;
    }
    this.#arranged = true;
  }

  /** Call when `arrangement` changes. */
  saveLayoutSoon() {
    clearTimeout(this.#layoutTimer);
    this.#layoutTimer = setTimeout(() => this.#saveLayout(), LAYOUT_PAUSE);
  }

  async #saveLayout() {
    clearTimeout(this.#layoutTimer);
    const { vault, arrangement } = this;
    const layout = JSON.stringify(arrangement);
    if (!vault || !this.#arranged || layout === this.#savedLayout) return;
    this.#savedLayout = layout;
    const result = await commands.saveLayout(vault.path, arrangement);
    if (result.status === "error" && result.error.kind !== "noVault") {
      this.error = result.error.message;
    }
  }

  #addTab(tab: Buffer) {
    tab.onGone = (chosen) => {
      if (chosen) this.#removeTabs((other) => other === tab);
      else this.#leave(tab);
    };
    this.tabs.push(tab);
  }

  /** Closes the tab of a note that is gone, unless it comes back. */
  async #leave(tab: Buffer) {
    if (this.#leaving.has(tab)) return;
    this.#leaving.add(tab);
    await new Promise((resolve) => setTimeout(resolve, GONE_PAUSE));
    this.#leaving.delete(tab);
    if (!this.tabs.includes(tab)) return;
    await this.refresh();
    const isBack = this.entries.some(({ path, folder }) => path === tab.path && !folder);
    // The user may have begun to write in it.
    if (isBack || tab.dirty) return tab.diskChanged();
    for (const pane of this.panes) if (pane.tabs.includes(tab)) this.#remember(pane, tab);
    this.#removeTabs((other) => other === tab);
    this.#gone.push(title(tab.path));
    clearTimeout(this.#goneTimer);
    this.#goneTimer = setTimeout(() => this.#sayGone(), GONE_TOGETHER);
  }

  /** A tab should not close by itself without a word. */
  async #sayGone() {
    const gone = this.#gone;
    this.#gone = [];
    const one = `“${gone[0]}” is no longer there, so its tab closed.`;
    const many = `${gone.length} open notes are no longer there, so their tabs closed.`;
    this.notice = {
      text: gone.length === 1 ? one : many,
      action: { name: "Show history", run: () => this.commands.run("sidebar.history") },
    };
    await tick();
    if (document.activeElement === document.body) await this.focusNote();
  }

  #clear(vault: VaultInfo | null) {
    clearTimeout(this.#layoutTimer);
    this.#arranged = false;
    this.#savedLayout = "";
    this.tabs = [];
    this.layout = { pane: new Pane() };
    this.pane = firstOf(this.layout);
    this.plugins.clear();
    this.graph.clear();
    this.settings.clear();
    this.entries = [];
    this.unreviewed = [];
    this.closed = [];
    this.#starts = [];
    this.#gone = [];
    clearTimeout(this.#goneTimer);
    this.#traced = new Map();
    this.notice = null;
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

  /** Calls `listener` to format what is selected in the note in use. Returns a way to stop. */
  onFormat(listener: (format: Format) => void): () => void {
    this.#format.add(listener);
    return () => this.#format.delete(listener);
  }

  format(format: Format) {
    // A shortcut pressed while writing something other than a note.
    if (document.activeElement?.matches("input, textarea")) return;
    for (const listener of this.#format) listener(format);
  }

  /** Calls `listener` when notes may have changed. Returns a way to stop. */
  onNotesChanged(listener: () => void): () => void {
    this.#notesChanged.add(listener);
    return () => this.#notesChanged.delete(listener);
  }

  /** Hides everything but the note, or brings back what showed before. */
  toggleBare() {
    const before = this.bare ? this.#before : null;
    this.#before = before ? null : { sidebar: this.sidebar, details: this.details };
    this.sidebar = before?.sidebar ?? false;
    this.details = before?.details ?? null;
    return this.focusEditor();
  }

  /** Call when `bare` changes, so that hiding the sidebar later hides only that. */
  settleBare() {
    if (!this.bare) this.#before = null;
  }

  /** Remembered on this computer, for every vault. */
  resizeSidebar(width: number) {
    this.sidebarWidth = Math.round(Math.min(SIDEBAR.max, Math.max(SIDEBAR.min, width)));
    localStorage.setItem(SIDEBAR_WIDTH, String(this.sidebarWidth));
  }

  async focusEditor(line?: number) {
    await tick();
    for (const listener of this.#focusEditor) listener(line);
  }

  /** As `focusEditor`, but where there is no note, takes the keyboard to what says so. */
  async focusNote() {
    await this.focusEditor();
    if (document.activeElement !== document.body) return;
    const there = document.querySelector<HTMLElement>(
      this.pane.view ? "main .view" : "main .empty",
    );
    if (!there) return;
    there.tabIndex = -1;
    there.focus();
  }

  /** Calls `listener` for where a note is scrolled to. Returns a way to stop. */
  onPlace(listener: (pane: Pane, buffer: Buffer) => Place | undefined): () => void {
    this.#places.add(listener);
    return () => this.#places.delete(listener);
  }

  #placeOf(pane: Pane, buffer: Buffer): Place | undefined {
    for (const place of this.#places) {
      const found = place(pane, buffer);
      if (found) return found;
    }
  }

  /** Where to be in a note that is being shown, if it was open before. */
  placeFor(pane: Pane, buffer: Buffer): Place | undefined {
    const is = (start: { pane: Pane; path: string }) =>
      start.pane === pane && start.path === buffer.path;
    const found = this.#starts.find(is);
    this.#starts = this.#starts.filter((start) => !is(start));
    return found?.place;
  }

  #startAt(pane: Pane, path: string, place: Place | undefined) {
    if (place) this.#starts.push({ pane, path, place });
  }

  /** The tab `buffer` is about to show in `to`, as it does in `from`. */
  #carryPlace(buffer: Buffer, from: Pane, to: Pane) {
    if (!to.tabs.includes(buffer)) this.#startAt(to, buffer.path, this.#placeOf(from, buffer));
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
    const [saved] = await Promise.all([
      Promise.all(this.tabs.map((tab) => tab.flush())),
      this.#saveLayout(),
    ]);
    return saved.every(Boolean);
  }

  /** With `preview`, only until another is opened like that, or the user does more with it. */
  async openNote(path: string, preview = false) {
    const asked = ++this.#asked;
    const opened = ++this.#opened;
    // Known at once, as another may be opened meanwhile.
    if (!preview) this.#keeping.add(path);
    const tab = await this.#load(path);
    const kept = this.#keeping.has(path);
    if (!preview) this.#keeping.delete(path);
    if (!tab) return;
    if (!preview) this.keep(tab);
    if (asked === this.#asked) {
      const { pane } = this;
      const isNew = !pane.tabs.includes(tab);
      const { preview: last } = pane;
      this.activePath = path;
      if (!kept && isNew) {
        pane.preview = tab;
        // It is clean, as an edit would have kept it.
        if (last && !last.dirty && !last.unsaved && !this.#keeping.has(last.path)) {
          const at = pane.tabs.indexOf(last);
          pane.tabs = pane.tabs.filter((other) => other !== tab).toSpliced(at, 0, tab);
          await this.closeTab(last.path, pane, false);
        }
      }
    } else if (!this.panes.some(({ tabs }) => tabs.includes(tab))) {
      // The user has gone on to something else meanwhile.
      if (!kept && opened !== this.#opened) {
        this.tabs = this.tabs.filter((other) => other !== tab);
        await this.#run(commands.closeNote(path));
        return;
      }
      this.pane.tabs = [...this.pane.tabs, tab];
      this.pane.active ??= tab;
    }
  }

  /** The buffer of a note, which is opened if need be. */
  async #load(path: string): Promise<Buffer | undefined> {
    const find = () => this.tabs.find((tab) => tab.path === path);
    const open = find();
    if (open) return open;
    const note = await this.#run(commands.openNote(path));
    if (!note) return;
    // A second click may have opened it meanwhile.
    if (!find()) this.#addTab(new Buffer(commands, path, note));
    return find();
  }

  /** Keeps a tab that another note would have taken the place of. */
  keep(tab: Buffer) {
    for (const pane of this.panes) if (pane.preview === tab) pane.preview = null;
  }

  /** Returns whether it closed. With `remember`, it can be opened again. */
  async closeTab(path: string, pane = this.pane, remember = true): Promise<boolean> {
    const tab = pane.tabs.find((tab) => tab.path === path);
    if (!tab) return true;
    const elsewhere = () => this.panes.some((p) => p !== pane && p.tabs.includes(tab));
    if (!elsewhere() && !(await tab.flush())) {
      // It is showing why.
      this.pane = pane;
      this.activePath = path;
      tab.refused++;
      return false;
    }
    // Something else may have closed it meanwhile.
    if (!pane.tabs.includes(tab)) return true;
    if (remember) this.#remember(pane, tab);
    this.#take(pane, (other) => other === tab);
    if (elsewhere()) return true;
    this.tabs = this.tabs.filter((other) => other !== tab);
    await this.#run(commands.closeNote(tab.path));
    return true;
  }

  /** So that it can be opened again. */
  #remember(pane: Pane, tab: Buffer) {
    const at = pane.tabs.indexOf(tab);
    const closed = { path: tab.path, pane, at, place: this.#placeOf(pane, tab) };
    this.closed = [...this.closed, closed].slice(-MAX_CLOSED);
  }

  /** Closes those that it can. Returns whether they all closed. */
  async closeTabs(tabs: Buffer[], pane = this.pane): Promise<boolean> {
    let all = true;
    for (const tab of tabs) if (!(await this.closeTab(tab.path, pane))) all = false;
    return all;
  }

  /** Does what closes or opens a tab after any that was asked for before. */
  inTurn(action: () => Promise<unknown>): Promise<unknown> {
    this.#turn = this.#turn.then(action, action);
    return this.#turn;
  }

  /** Closes a note in every pane. */
  async closeNote(tab: Buffer) {
    for (const pane of this.panes) if (!(await this.closeTab(tab.path, pane))) return;
  }

  /** Opens the tab that closed last, where it was. */
  reopenTab() {
    return this.inTurn(() => this.#reopen());
  }

  async #reopen() {
    while (true) {
      const last = this.closed.at(-1);
      if (!last) {
        this.notice = { text: "The notes whose tabs you closed are no longer there." };
        return;
      }
      this.closed = this.closed.slice(0, -1);
      if (!this.entries.some(({ path, folder }) => path === last.path && !folder)) continue;
      const pane = this.panes.includes(last.pane) ? last.pane : this.pane;
      const isNew = !pane.tabs.some(({ path }) => path === last.path);
      this.pane = pane;
      if (isNew) this.#startAt(pane, last.path, last.place);
      await this.openNote(last.path);
      const tab = pane.tabs.find(({ path }) => path === last.path);
      if (tab && isNew && pane === last.pane) {
        pane.tabs = pane.tabs.filter((other) => other !== tab).toSpliced(last.at, 0, tab);
      }
      await this.focusEditor();
      return;
    }
  }

  /** Activates the tab `step` places along, wrapping around. */
  cycleTabs(step: number) {
    const { tabs, active } = this.pane;
    const index = active ? tabs.indexOf(active) : -1;
    const next = tabs[(index + step + tabs.length) % tabs.length];
    if (next) this.activePath = next.path;
  }

  /** Puts another pane beside the one in use, or below it, with the same note. */
  split(vertical: boolean) {
    const { width, height } = this.pane;
    const room = vertical ? height / 2 >= LEAST_PANE.height : width / 2 >= LEAST_PANE.width;
    if (!room) {
      this.notice = { text: "There's no room here for another pane." };
      return;
    }
    const pane = new Pane();
    const { active } = this;
    if (active) {
      this.#carryPlace(active, this.pane, pane);
      pane.tabs = [active];
      pane.active = active;
    }
    this.layout = splitPane(this.layout, this.pane, pane, vertical);
    this.pane = pane;
    this.focusEditor();
  }

  /** Its tabs go to the pane before it, or after the first. */
  closePane(pane = this.pane) {
    const { panes } = this;
    const at = panes.indexOf(pane);
    const to = panes[at - 1] ?? panes[at + 1];
    if (!to) return;
    for (const tab of pane.tabs) this.#carryPlace(tab, pane, to);
    to.tabs = [...to.tabs, ...pane.tabs.filter((tab) => !to.tabs.includes(tab))];
    if (this.pane === pane) {
      // What the user is reading stays.
      to.active = pane.active ?? to.active;
      to.view = pane.view;
      this.pane = to;
    }
    to.active ??= pane.active;
    pane.tabs = [];
    this.#removePane(pane);
    this.focusNote();
  }

  /** Goes to the pane `step` places along, wrapping around. */
  cyclePanes(step: number) {
    const { panes } = this;
    const next = panes[(panes.indexOf(this.pane) + step + panes.length) % panes.length];
    if (next) this.pane = next;
    this.focusEditor();
  }

  /** To before tab `at`, or the end. */
  moveTab(tab: Buffer, from: Pane, to: Pane, at = to.tabs.length) {
    this.keep(tab);
    this.#carryPlace(tab, from, to);
    const was = to.tabs.indexOf(tab);
    const rest = to.tabs.filter((other) => other !== tab);
    to.tabs = rest.toSpliced(was >= 0 && was < at ? at - 1 : at, 0, tab);
    if (from !== to) this.#take(from, (other) => other === tab);
    this.pane = to;
    this.activePath = tab.path;
    this.focusEditor();
  }

  /** Moves the active tab along by one. */
  shiftTab(step: 1 | -1) {
    const { pane } = this;
    if (!pane.active) return;
    const at = pane.tabs.indexOf(pane.active) + step;
    if (at < 0 || at >= pane.tabs.length) return;
    this.moveTab(pane.active, pane, pane, step > 0 ? at + 1 : at);
  }

  /** Shows the tabs for a moment when only the note shows. With `stay`, until the next time. */
  peek(stay = false) {
    if (!this.bare) return;
    this.peeking = true;
    clearTimeout(this.#peekTimer);
    if (stay) return;
    this.#peekTimer = setTimeout(() => {
      this.peeking = false;
    }, PEEK);
  }

  /** Takes tabs out of a pane, and the pane away if it is left with nothing. */
  #take(pane: Pane, remove: (tab: Buffer) => boolean) {
    const index = pane.active ? pane.tabs.indexOf(pane.active) : -1;
    const before = pane.tabs.slice(0, Math.max(0, index)).filter((tab) => !remove(tab)).length;
    const had = pane.tabs.length;
    pane.tabs = pane.tabs.filter((tab) => !remove(tab));
    if (pane.preview && remove(pane.preview)) pane.preview = null;
    if (pane.active && remove(pane.active)) {
      // The neighbor that takes its place, or the last tab.
      pane.active = pane.tabs[before] ?? pane.tabs.at(-1) ?? null;
    }
    if (had && !pane.tabs.length && !pane.view) this.#removePane(pane);
  }

  /** The last pane stays. */
  #removePane(pane: Pane) {
    const index = this.panes.indexOf(pane);
    const layout = removePane(this.layout, pane);
    if (!layout || index < 0) return;
    this.layout = layout;
    if (this.pane === pane) this.pane = this.panes[Math.max(0, index - 1)] ?? firstOf(layout);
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
      this.closed = this.closed.map((tab) => ({ ...tab, path: rebase(tab.path, from, to) }));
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
    this.#view({ turn: id });
  }

  showSettings() {
    this.#view({ settings: true });
  }

  showGraph() {
    this.#view({ graph: true });
  }

  /** The turn that is shown, if any. */
  get viewedTurn(): string | null {
    const { viewing } = this;
    return viewing && "turn" in viewing ? viewing.turn : null;
  }

  /** Shows an agent, or with `null`, what it takes to add one. */
  showAgent(id: string | null) {
    this.#view({ agent: id });
  }

  /** Goes back to the active note. */
  hideView() {
    this.#asked++;
    for (const pane of this.panes) pane.view = null;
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

  /** Runs something else that changes notes. Keeps open ones from being saved meanwhile. */
  async changeOpen<T extends { status: string }>(
    write: PluginWrite,
    action: () => Promise<T>,
  ): Promise<T> {
    // Moving a note changes links in others.
    const moves = write.kind === "move";
    const tabs = this.tabs.filter((tab) => moves || tab.path === write.path);
    try {
      for (const tab of tabs) {
        if (await tab.hold()) continue;
        throw new Error(`${basename(tab.path)} has changes that couldn't be saved.`);
      }
      const result = await action();
      if (moves && result.status === "ok") {
        for (const tab of tabs) tab.path = rebase(tab.path, write.from, write.to);
      }
      return result;
    } finally {
      for (const tab of tabs) tab.release();
      await Promise.all(tabs.map((tab) => tab.diskChanged()));
    }
  }

  /**
   * Finds who made changes to open notes that have moved since. Call when the notes or the turns to
   * review may have changed.
   */
  async traceChanges() {
    const paths = this.tabs.map(({ path }) => path);
    const trace = ++this.#traces;
    const found = new Map<string, string>();
    if (this.unreviewed.length) {
      for (const path of paths) {
        const result = await commands.highlights(path);
        const [newest] = result.status === "ok" ? result.data : [];
        if (newest) found.set(path, actorName(newest.actor));
        if (trace !== this.#traces) return;
      }
    }
    this.#traced = found;
  }

  #removeTabs(remove: (tab: Buffer) => boolean) {
    for (const pane of this.panes) this.#take(pane, remove);
    this.tabs = this.tabs.filter((tab) => !remove(tab));
  }

  async #changedOutside(paths: string[]) {
    const changed = new Set(paths);
    const before = new Set(this.entries.map(({ path }) => path));
    await this.refresh();
    await this.#followMoved(changed, before);
    for (const tab of this.tabs.filter((tab) => changed.has(tab.path))) tab.diskChanged();
  }

  /** Finds where another program moved open notes. `before` is what was there. */
  async #followMoved(changed: Set<string>, before: Set<string>) {
    const files = new Set(this.entries.filter(({ folder }) => !folder).map(({ path }) => path));
    let missing = this.tabs.filter(
      (tab) => (changed.has(tab.path) || this.#leaving.has(tab)) && !files.has(tab.path),
    );
    const isOpen = (path: string) => this.tabs.some((tab) => tab.path === path);
    const added = [...changed].filter((path) => files.has(path) && !isOpen(path));
    // With one gone and one come, they may be the same, whatever it says now.
    const [gone] = missing;
    const come = added.filter((path) => !before.has(path));
    const only = missing.length === 1 && come.length === 1 ? come[0] : undefined;
    for (const path of added.slice(0, MAX_FOLLOWED)) {
      if (!missing.length) return;
      const note = await commands.openNote(path);
      if (note.status === "error" || isOpen(path)) continue;
      const same = missing.filter((tab) => tab.isBasedOn(note.data));
      const alike =
        path === only && gone && basename(gone.path) === basename(path)
          ? gone
          : same.find((tab) => basename(tab.path) === basename(path));
      // Any two empty notes say the same.
      const sure = note.data.content !== "" || path === only;
      const moved = alike ?? (sure ? same[0] : undefined);
      if (moved) {
        moved.path = path;
        missing = missing.filter((tab) => tab !== moved);
      } else {
        await commands.closeNote(path);
      }
    }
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

function firstOf(layout: Layout<Pane>): Pane {
  return panesIn(layout)[0] ?? new Pane();
}

function describeLayout(layout: Layout<Pane>): LayoutNode {
  if ("pane" in layout) {
    const { tabs, active } = layout.pane;
    return { kind: "pane", tabs: tabs.map(({ path }) => path), active: active?.path ?? null };
  }
  return {
    kind: "split",
    vertical: layout.vertical,
    children: layout.children.map(describeLayout),
    sizes: layout.sizes.map((size) => Math.round(size * WHOLE)),
  };
}
