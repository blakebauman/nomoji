import { beforeEach, expect, test, vi } from "vitest";
import { Buffer, type Disk } from "./buffer.svelte";

/** A core with one note. The hash of a text is the text. */
class FakeDisk implements Disk {
  content: string | null = "one";
  saves: string[] = [];
  closed = 0;
  failure: string | null = null;
  draft: string | null = null;

  #error(kind: "stale" | "notFound" | "other", message = kind) {
    return { status: "error" as const, error: { kind, message } };
  }

  openNote: Disk["openNote"] = async () => {
    if (this.content === null) return this.#error("notFound");
    return { status: "ok", data: { content: this.content, hash: this.content } };
  };

  saveNote: Disk["saveNote"] = async (_path, text, expected) => {
    if (this.failure) return this.#error("other", this.failure as "other");
    if (this.content !== expected) return this.#error("stale");
    this.content = text;
    this.saves.push(text);
    return { status: "ok", data: text };
  };

  closeNote: Disk["closeNote"] = async () => {
    this.closed++;
    return { status: "ok", data: null };
  };

  saveDraft: Disk["saveDraft"] = async (_path, text) => {
    this.draft = text;
    return { status: "ok", data: null };
  };

  removeDraft: Disk["removeDraft"] = async () => {
    this.draft = null;
    return { status: "ok", data: null };
  };

  createNote: Disk["createNote"] = async () => {
    this.content ??= "";
    return { status: "ok", data: null };
  };
}

let disk: FakeDisk;
let buffer: Buffer;
const replaced = vi.fn();
const gone = vi.fn();

beforeEach(() => {
  vi.useFakeTimers();
  vi.resetAllMocks();
  disk = new FakeDisk();
  buffer = new Buffer(disk, "a.md", { content: "one", hash: "one" });
  buffer.onText(replaced);
  buffer.onGone = gone;
});

test("saves once typing pauses", async () => {
  buffer.edit("two", replaced);
  await vi.advanceTimersByTimeAsync(400);
  buffer.edit("three", replaced);
  await vi.advanceTimersByTimeAsync(400);
  expect(disk.saves).toEqual([]);
  await vi.advanceTimersByTimeAsync(100);
  expect(disk.saves).toEqual(["three"]);
  expect(buffer.dirty).toBe(false);
});

test("saves every few seconds while typing continues", async () => {
  for (let count = 0; count < 60; count++) {
    buffer.edit(`text ${count}`, replaced);
    await vi.advanceTimersByTimeAsync(200);
  }
  expect(disk.saves.length).toBeGreaterThanOrEqual(2);
});

test("an outside change replaces a note with no edits", async () => {
  disk.content = "theirs";
  await buffer.diskChanged();
  expect(buffer.text).toBe("theirs");
  expect(replaced).toHaveBeenCalledWith("theirs");
  expect(buffer.conflict).toBeNull();
});

test("an outside change never overwrites edits, and edits never overwrite it", async () => {
  buffer.edit("mine", replaced);
  disk.content = "theirs";
  expect(await buffer.flush()).toBe(false);
  expect(buffer.conflict).toMatchObject({ content: "theirs" });
  expect(buffer.text).toBe("mine");
  buffer.edit("mine, continued", replaced);
  await vi.advanceTimersByTimeAsync(10_000);
  expect(disk.content).toBe("theirs");
  expect(replaced).not.toHaveBeenCalled();
});

test("the same change on both sides is not a conflict", async () => {
  buffer.edit("same", replaced);
  disk.content = "same";
  await buffer.diskChanged();
  expect(buffer.conflict).toBeNull();
  expect(buffer.dirty).toBe(false);
});

test("keeping mine saves the latest text over theirs", async () => {
  buffer.edit("mine", replaced);
  disk.content = "theirs";
  await buffer.flush();
  buffer.edit("mine, continued", replaced);
  await buffer.keepMine();
  expect(disk.content).toBe("mine, continued");
  expect(buffer.conflict).toBeNull();
});

test("using the disk's version records mine in a turn of its own first", async () => {
  buffer.edit("mine", replaced);
  disk.content = "theirs";
  await buffer.flush();
  await buffer.useDisk();
  expect(disk.saves).toEqual(["mine", "theirs"]);
  expect(disk.closed).toBe(1);
  expect(buffer.text).toBe("theirs");
  expect(replaced).toHaveBeenLastCalledWith("theirs");
  expect(buffer.dirty).toBe(false);
});

test("what is typed after the first save of taking the disk's version is kept", async () => {
  buffer.edit("mine", replaced);
  disk.content = "theirs";
  await buffer.flush();
  const { closeNote } = disk;
  disk.closeNote = (path) => {
    buffer.edit("mine, continued", replaced);
    return closeNote(path);
  };
  await buffer.useDisk();
  await buffer.flush();
  expect(buffer.text).toBe("mine, continued");
  expect(disk.saves).toEqual(["mine", "theirs", "mine, continued"]);
});

test("a second outside change during a conflict is noticed before it is overwritten", async () => {
  buffer.edit("mine", replaced);
  disk.content = "theirs";
  await buffer.flush();
  disk.content = "theirs again";
  await buffer.keepMine();
  expect(disk.content).toBe("theirs again");
  expect(buffer.conflict).toMatchObject({ content: "theirs again" });
});

test("a deleted note with edits can be kept or discarded", async () => {
  buffer.edit("mine", replaced);
  disk.content = null;
  await buffer.diskChanged();
  expect(buffer.conflict).toBe("deleted");
  expect(gone).not.toHaveBeenCalled();
  await buffer.keepMine();
  expect(disk.content).toBe("mine");
  expect(buffer.conflict).toBeNull();

  buffer.edit("more", replaced);
  disk.content = null;
  await buffer.diskChanged();
  await buffer.useDisk();
  expect(gone).toHaveBeenCalledOnce();
});

test("a deleted note without edits just goes", async () => {
  disk.content = null;
  await buffer.diskChanged();
  expect(gone).toHaveBeenCalledOnce();
});

test("a failed save keeps the text and can be retried", async () => {
  buffer.edit("mine", replaced);
  disk.failure = "disk full";
  expect(await buffer.flush()).toBe(false);
  expect(buffer.error).toBe("disk full");
  disk.failure = null;
  expect(await buffer.flush()).toBe(true);
  expect(buffer.error).toBeNull();
  expect(disk.content).toBe("mine");
});

test("nothing is saved while the note is moving", async () => {
  buffer.edit("two", replaced);
  expect(await buffer.hold()).toBe(true);
  buffer.edit("three", replaced);
  await vi.advanceTimersByTimeAsync(10_000);
  expect(disk.saves).toEqual(["two"]);
  buffer.release();
  await vi.advanceTimersByTimeAsync(1000);
  expect(disk.saves).toEqual(["two", "three"]);
});

test.each([
  ["keepMine", "mine, continued"],
  ["useDisk", "theirs"],
] as const)("a conflict keeps a draft until %s settles it", async (settle, result) => {
  buffer.edit("mine", replaced);
  expect(buffer.safe).toBe(false);
  disk.content = "theirs";
  await buffer.diskChanged();
  expect(disk.draft).toBe("mine");
  expect(buffer.safe).toBe(true);
  buffer.edit("mine, continued", replaced);
  expect(buffer.safe).toBe(false);
  await vi.advanceTimersByTimeAsync(1000);
  expect(disk.draft).toBe("mine, continued");
  await buffer[settle]();
  expect(disk.draft).toBeNull();
  expect(disk.content).toBe(result);
});

test("ordinary saves keep no draft, and a failed one does until it works", async () => {
  const saveDraft = vi.spyOn(disk, "saveDraft");
  buffer.edit("two", replaced);
  await buffer.flush();
  expect(saveDraft).not.toHaveBeenCalled();
  disk.failure = "disk full";
  buffer.edit("three", replaced);
  await buffer.flush();
  expect(disk.draft).toBe("three");
  disk.failure = null;
  await buffer.flush();
  expect(disk.draft).toBeNull();
});

test.each([
  ["theirs", "keepMine", "mine"],
  ["theirs", "useDisk", "theirs"],
  [null, "keepMine", "mine"],
  [null, "useDisk", null],
] as const)(
  "a draft comes back as a conflict with %j, settled by %s",
  async (on, settle, result) => {
    disk.content = on;
    disk.draft = "mine";
    const note = on === null ? null : { content: on, hash: on };
    buffer = Buffer.restore(disk, "a.md", "mine", note);
    expect(buffer.restored).toBe(true);
    // Nothing happens until it is settled.
    await buffer.diskChanged();
    expect(buffer.conflict).not.toBeNull();
    expect(disk.content).toBe(on);
    expect(disk.draft).toBe("mine");
    await buffer[settle]();
    expect(disk.content).toBe(result);
    expect(disk.draft).toBeNull();
  },
);

test("a draft that comes back goes once settled, with nothing else happening", async () => {
  disk.content = "theirs";
  disk.draft = "mine";
  buffer = Buffer.restore(disk, "a.md", "mine", { content: "theirs", hash: "theirs" });
  expect(buffer.safe).toBe(true);
  await buffer.keepMine();
  expect(disk.draft).toBeNull();
});

test("an edit reaches the note's other editors, but not the one it was made in", () => {
  const other = vi.fn();
  const stop = buffer.onText(other);
  buffer.edit("two", replaced);
  expect(other).toHaveBeenCalledExactlyOnceWith("two");
  expect(replaced).not.toHaveBeenCalled();
  stop();
  buffer.edit("three", replaced);
  expect(other).toHaveBeenCalledOnce();
});
