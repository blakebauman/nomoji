/**
 * What a NOMOJI plugin is made of, and what it can use. Version 1.
 *
 * Within a version, things are only ever added. See `docs/plugins.md`.
 */

/** The contents of a plugin's `manifest.json`. */
export interface PluginManifest {
  /** Lowercase letters, digits and hyphens, as the plugin's folder is called. */
  readonly id: string;
  readonly name: string;
  readonly version: string;
  readonly description?: string;
  /** The version of this API that it is written for. */
  readonly apiVersion: 1;
}

/** What `main.js` exports as its default. */
export interface Plugin {
  /** Called when the plugin is switched on, and when its vault is opened. */
  start(api: PluginApi): void | Promise<void>;
  /** Called when it stops. All that it added through the API is taken back without it. */
  stop?(): void | Promise<void>;
}

/** Takes back what was added. */
export type Stop = () => void;

/** Puts something in `element`. May return what to call when it is no longer shown. */
// biome-ignore lint/suspicious/noConfusingVoidType: most return nothing.
export type Show = (element: HTMLElement) => Stop | void;

export interface PluginApi {
  readonly version: 1;
  readonly manifest: PluginManifest;
  readonly commands: Commands;
  readonly ribbon: Ribbon;
  readonly statusBar: StatusBar;
  readonly sidebar: Sidebar;
  readonly settings: SettingsTabs;
  readonly editor: Editor;
  readonly notes: Notes;
  readonly data: Data;
  readonly agents: Agents;
}

export interface Commands {
  /** Adds something to the command palette. */
  add(command: Command): Stop;
}

export interface Command {
  /** Unlike those of the plugin's other commands. */
  readonly id: string;
  readonly name: string;
  /** Such as `Mod+Shift+Y`, where `Mod` is Command on a Mac and Control elsewhere. */
  readonly shortcut?: string;
  /** Whether it can be done now. Always, if not given. */
  readonly when?: () => boolean;
  readonly run: () => unknown;
}

export interface Ribbon {
  /** Adds a button to the top of the sidebar. */
  add(button: RibbonButton): Stop;
}

export interface RibbonButton {
  readonly name: string;
  /** The `d` of an SVG path, drawn as [Lucide](https://lucide.dev) icons are: a line in a square of 24 by 24. */
  readonly icon: string;
  readonly run: () => unknown;
}

export interface StatusBar {
  /** Adds some text to the bottom of the window. */
  add(item: StatusItem): StatusHandle;
}

export interface StatusItem {
  readonly text: string;
  /** What clicking it does. */
  readonly run?: () => unknown;
}

export interface StatusHandle {
  /** Changes the text. An empty one hides the item. */
  set(text: string): void;
  remove: Stop;
}

export interface Sidebar {
  /** Adds a view to the sidebar, with a button and a command that show it. */
  add(view: SidebarView): Stop;
}

export interface SidebarView {
  readonly name: string;
  /** The `d` of an SVG path, drawn as [Lucide](https://lucide.dev) icons are: a line in a square of 24 by 24. */
  readonly icon: string;
  /** Called each time the user goes to the view. */
  readonly show: Show;
}

export interface SettingsTabs {
  /** Adds a tab to the settings. */
  add(tab: SettingsTab): Stop;
}

export interface SettingsTab {
  readonly name: string;
  /** Called each time the user goes to the tab. */
  readonly show: Show;
}

export interface Editor {
  /** Adds a CodeMirror extension to the editor of every note. */
  extend(extension: unknown): Stop;
  /** Draws the code blocks in a language as something else, unless the cursor is in them. */
  drawCode(language: string, draw: DrawCode): Stop;
  /** Changes what NOMOJI draws in place of Markdown. Called after each thing is drawn. */
  process(processor: Processor): Stop;
  readonly codemirror: CodeMirror;
}

/** `path` is the note that the code is in, or `null` if it is the one that is open. */
export type DrawCode = (
  source: string,
  element: HTMLElement,
  path: string | null,
  // biome-ignore lint/suspicious/noConfusingVoidType: most return nothing.
) => Stop | void;

/** `path` is the note that the element is in, or `null` if it is the one that is open. */
export type Processor = (element: HTMLElement, kind: DrawnKind, path: string | null) => void;

export type DrawnKind = "table" | "math" | "embed" | "code";

/**
 * The app's copy of the CodeMirror packages. An extension made with another copy doesn't work. To
 * have types, use `api.editor.codemirror.view as typeof import("@codemirror/view")`.
 */
export interface CodeMirror {
  readonly autocomplete: unknown;
  readonly commands: unknown;
  readonly language: unknown;
  readonly state: unknown;
  readonly view: unknown;
}

export interface Notes {
  /** The paths of all files, such as `Projects/Atlas.md`. */
  list(): string[];
  /** The note that the user is in. */
  active(): Note | null;
  /** Calls `listener` when that changes, or its text does. */
  onActive(listener: (note: Note | null) => void): Stop;
  /** Calls `listener` when notes may have been added, changed, moved or removed. */
  onChange(listener: () => void): Stop;
  /** The text of a note as it was last saved. */
  read(path: string): Promise<string>;
  /** The paths of notes that match, best first. Takes what the search in the sidebar does. */
  search(query: string): Promise<string[]>;
  /** Shows a note. */
  open(path: string): Promise<void>;
  /**
   * Changes notes in a turn, which the user can review and revert. Fails if an agent or another
   * plugin has a turn there. If `make` throws, the turn is abandoned, and what it did stays.
   */
  change<T>(options: ChangeOptions, make: (turn: Turn) => Promise<T> | T): Promise<T>;
}

export interface Note {
  readonly path: string;
  readonly text: string;
}

export interface ChangeOptions {
  /** Globs for all that the turn may change. `Projects/**` is everything in Projects. */
  readonly scope: readonly string[];
  /** What it is for. The user sees this. */
  readonly intent: string;
  /** What was done. The user sees this too. */
  readonly memo?: string;
}

export interface Turn {
  create(path: string, text: string): Promise<void>;
  /** Replaces the text of a note with what `change` makes of it. */
  edit(path: string, change: (text: string) => string): Promise<void>;
  /** Moves a note, and updates the links to it that the turn's scope covers. */
  move(from: string, to: string): Promise<void>;
  delete(path: string): Promise<void>;
}

/** Somewhere to keep things with the vault. */
export interface Data {
  /** What was saved, or `undefined`. */
  load(): Promise<unknown>;
  /** `value` must be something that JSON can hold, of at most 5 MB. */
  save(value: unknown): Promise<void>;
}

export interface Agents {
  /** Adds a tool for the agents that the user lets use plugins' tools. */
  addTool(tool: Tool): Stop;
}

export interface Tool {
  /** Lowercase letters, digits and single underscores. Agents see `<plugin>__<name>`. */
  readonly name: string;
  /** What it does, for the agent. */
  readonly description: string;
  /** A JSON Schema for the arguments, of type `object`. Check them: agents make mistakes. */
  readonly arguments: { readonly type: "object"; readonly [key: string]: unknown };
  /** Whether it leaves everything as it was. */
  readonly readOnly: boolean;
  /** Returns what JSON can hold. Has 30 seconds. */
  readonly run: (given: Record<string, unknown>, call: ToolCall) => unknown;
}

/** An agent's use of a tool. */
export interface ToolCall {
  /** The agent's id. */
  readonly agent: string;
  /**
   * Uses one of NOMOJI's own tools, such as `read_note`, as that agent: with its permissions, and
   * in its turn. Use this for anything in the vault, so that the agent can't do more than it may.
   */
  use(tool: string, given: Record<string, unknown>): Promise<unknown>;
}
