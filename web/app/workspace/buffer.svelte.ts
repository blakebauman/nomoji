import type { commands, NoteContent } from "@nomoji/ipc";

/** The parts of the core a buffer uses. */
export type Disk = Pick<
  typeof commands,
  "openNote" | "saveNote" | "closeNote" | "createNote" | "saveDraft" | "removeDraft"
>;

/** What another program did to a note that has unsaved edits. */
export type Conflict = NoteContent | "deleted";

/** How long typing must pause before saving. */
const PAUSE = 500;
/** How long to go without saving while typing continues. */
const MAX_WAIT = 5000;

let nextId = 1;

/** An open note: the text in its editor and how that relates to the disk. */
export class Buffer {
  /** Stays the same when the note moves. */
  readonly id = nextId++;
  path = $state("");
  conflict = $state.raw<Conflict | null>(null);
  /** Whether the conflict is from before the app last closed. */
  restored = $state(false);
  /** Why the last save failed. */
  error = $state<string | null>(null);
  text = $state.raw("");
  /** Goes up each time the note could not close, since it is not saved. */
  refused = $state(0);
  /**
   * Called when another program deletes the note and nothing here would be lost. `chosen` is whether
   * the user said to let it go.
   */
  onGone: (chosen: boolean) => void = () => {};

  #disk: Disk;
  #editors = new Set<(text: string) => void>();
  #saved: string;
  #hash: string;
  #timer: ReturnType<typeof setTimeout> | undefined;
  #unsavedSince: number | null = null;
  #held = false;
  /** The text kept as a draft. */
  #draft: string | null = null;
  #queue: Promise<unknown> = Promise.resolve();

  constructor(disk: Disk, path: string, note: NoteContent) {
    this.#disk = disk;
    this.path = path;
    this.text = this.#saved = note.content;
    this.#hash = note.hash;
  }

  /** A note whose text was kept as a draft. `note` is what is on disk: `null` if it is gone. */
  static restore(disk: Disk, path: string, text: string, note: NoteContent | null): Buffer {
    const buffer = new Buffer(disk, path, { content: note?.content ?? "", hash: "" });
    // Without a hash, nothing on disk looks like what this text was based on.
    buffer.text = text;
    // Not chained: in development, Svelte 5.60 would set a public `draft` instead.
    buffer.#draft = text;
    buffer.conflict = note ?? "deleted";
    buffer.restored = true;
    return buffer;
  }

  /** Whether closing the app now would lose nothing. */
  get safe() {
    return !this.dirty || this.#draft === this.text;
  }

  get dirty() {
    return this.text !== this.#saved;
  }

  /** Whether the user has to do something for it to be saved. */
  get unsaved() {
    return this.conflict !== null || this.error !== null;
  }

  /** Whether this is what was on disk when last looked at, going by what is there now. */
  isBasedOn(note: NoteContent) {
    const seen = this.conflict !== null && this.conflict !== "deleted" ? this.conflict.hash : null;
    return note.hash === this.#hash || note.hash === seen;
  }

  /** Calls `editor` when the text changes other than by its own edits. Returns a way to stop. */
  onText(editor: (text: string) => void): () => void {
    this.#editors.add(editor);
    return () => this.#editors.delete(editor);
  }

  /** `editor` is the one that was typed in, as given to `onText`. */
  edit(text: string, editor?: (text: string) => void) {
    this.text = text;
    for (const other of this.#editors) if (other !== editor) other(text);
    this.#saveSoon();
  }

  /** Saves now. Returns whether everything is saved. */
  async flush(): Promise<boolean> {
    clearTimeout(this.#timer);
    await this.#inOrder(() => this.#save());
    return !this.dirty;
  }

  /** Saves, then puts off further saves until `release`, so that the note can move. */
  async hold(): Promise<boolean> {
    const saved = await this.flush();
    this.#held = saved;
    return saved;
  }

  release() {
    this.#held = false;
    if (this.dirty) this.#saveSoon();
  }

  /** Call when another program may have changed the note. */
  diskChanged(): Promise<void> {
    return this.#inOrder(() => this.#compare());
  }

  /** Settles a conflict by overwriting the disk. What was there stays in the history. */
  keepMine(): Promise<void> {
    return this.#inOrder(async () => {
      if (this.conflict === null) return;
      if (this.conflict === "deleted") {
        const created = await this.#disk.createNote(this.path);
        // If it has come back, this finds it.
        if (created.status === "error" && created.error.kind !== "exists") {
          this.error = created.error.message;
          return;
        }
        this.#saved = "";
        this.#hash = "";
        this.conflict = null;
        const note = await this.#open();
        if (!note) return;
        if (note.content !== "") {
          this.conflict = note;
          return;
        }
        this.#hash = note.hash;
      } else {
        this.#saved = this.conflict.content;
        this.#hash = this.conflict.hash;
        this.conflict = null;
      }
      await this.#save();
    });
  }

  /**
   * Settles a conflict by taking the disk's version. This one is saved to the history first.
   * Anything typed meanwhile is kept, and saved over the disk's version like any other edit.
   */
  useDisk(): Promise<void> {
    return this.#inOrder(async () => {
      const theirs = this.conflict;
      if (theirs === null) return;
      if (theirs === "deleted") {
        this.text = this.#saved;
        this.conflict = null;
        this.onGone(true);
        return;
      }
      const mine = this.text;
      const recorded = await this.#disk.saveNote(this.path, mine, theirs.hash);
      if (recorded.status === "error") return this.#failed(recorded.error);
      this.#saved = mine;
      this.#hash = recorded.data;
      this.conflict = null;
      // Closing ends the turn. Otherwise the two saves would cancel out and leave no record.
      await this.#disk.closeNote(this.path);
      if (!(await this.#open())) return;
      const restored = await this.#disk.saveNote(this.path, theirs.content, this.#hash);
      if (restored.status === "error") return this.#failed(restored.error);
      if (this.text === mine) {
        this.#adopt({ content: theirs.content, hash: restored.data });
      } else {
        this.#saved = theirs.content;
        this.#hash = restored.data;
        this.#saveSoon();
      }
    });
  }

  #saveSoon() {
    if (this.#held) return;
    const now = Date.now();
    this.#unsavedSince ??= now;
    const wait = Math.max(0, Math.min(PAUSE, this.#unsavedSince + MAX_WAIT - now));
    clearTimeout(this.#timer);
    this.#timer = setTimeout(() => this.flush(), wait);
  }

  async #save() {
    this.#unsavedSince = null;
    while (this.dirty && this.conflict === null && !this.#held) {
      const text = this.text;
      const result = await this.#disk.saveNote(this.path, text, this.#hash);
      if (result.status === "error") return this.#failed(result.error);
      this.#saved = text;
      this.#hash = result.data;
      this.error = null;
    }
  }

  async #failed(error: { kind: string; message: string }) {
    if (error.kind === "stale" || error.kind === "notFound") await this.#compare();
    else this.error = error.message;
  }

  async #compare() {
    const note = await this.#open();
    if (note === undefined) return;
    if (note === null) {
      if (this.dirty) this.conflict = "deleted";
      else this.onGone(false);
    } else if (note.hash === this.#hash) {
      this.conflict = null;
    } else if (!this.dirty || note.content === this.text) {
      this.#adopt(note);
    } else {
      this.conflict = note;
    }
  }

  /** Keeps a draft of text that cannot be saved, until it can. */
  async #updateDraft() {
    if (this.conflict === null) this.restored = false;
    if (!this.unsaved) this.refused = 0;
    const { text } = this;
    if (this.dirty) {
      const stuck = this.conflict !== null || this.error !== null;
      if (!stuck || this.#draft === text) return;
      const result = await this.#disk.saveDraft(this.path, text);
      if (result.status === "ok") this.#draft = text;
      else this.error = result.error.message;
    } else if (this.#draft !== null && this.conflict === null) {
      const result = await this.#disk.removeDraft(this.path);
      if (result.status === "ok") this.#draft = null;
      else this.error = result.error.message;
    }
  }

  /** The note on disk: `null` if it is gone, `undefined` if it could not be read. */
  async #open(): Promise<NoteContent | null | undefined> {
    const result = await this.#disk.openNote(this.path);
    if (result.status === "ok") return result.data;
    if (result.error.kind === "notFound") return null;
    this.error = result.error.message;
  }

  #adopt(note: NoteContent) {
    const replace = this.text !== note.content;
    this.text = this.#saved = note.content;
    this.#hash = note.hash;
    this.conflict = null;
    this.error = null;
    if (replace) for (const editor of this.#editors) editor(note.content);
  }

  /** Runs `action` after any earlier one has finished. */
  #inOrder(action: () => Promise<void>): Promise<void> {
    const failed = (error: unknown) => {
      this.error = error instanceof Error ? error.message : String(error);
    };
    const run = this.#queue
      .then(action)
      .catch(failed)
      .then(() => this.#updateDraft())
      .catch(failed);
    this.#queue = run;
    return run;
  }
}
