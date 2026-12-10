import type { FileChange, TurnInfo } from "@nomoji/ipc";
import { expect, test } from "vitest";
import { describeTurn, formatTime, parseDiff, parseMemo } from "./turn";

const change = (kind: FileChange["kind"], path: string, from: string | null = null) => ({
  kind,
  path,
  from,
  diff: null,
});

function turn(changes: FileChange[], more: Partial<TurnInfo> = {}): TurnInfo {
  return {
    id: "1",
    actor: { kind: "human", id: "local" },
    status: "completed",
    started: "",
    completed: null,
    intent: null,
    reason: null,
    reverts: null,
    awaitsReview: false,
    reply: null,
    files: changes.length,
    changes,
    ...more,
  };
}

test("turns say what they did", () => {
  const [a, b] = [change("modified", "x/a.md"), change("created", "b.md")];
  expect(describeTurn(turn([a]))).toBe("Edited a");
  expect(describeTurn(turn([a, a]))).toBe("Edited 2 files");
  expect(describeTurn(turn([a, b]))).toBe("Changed 2 files");
  expect(describeTurn(turn([a], { files: 9 }))).toBe("Changed 9 files");
  expect(describeTurn(turn([]))).toBe("Changed nothing");
  expect(describeTurn(turn([change("renamed", "b.md", "a.md")]))).toBe("Renamed a to b");
  expect(describeTurn(turn([change("renamed", "x/a.md", "a.md")]))).toBe("Moved a to x");
  expect(describeTurn(turn([change("renamed", "a.md", "x/a.md")]))).toBe("Moved a to the vault");
  expect(describeTurn(turn([b], { reverts: "0" }))).toBe("Undid a turn: created b");
});

test("times are short", () => {
  const now = new Date(2026, 11, 9, 12);
  const at = (...parts: [number, number, number, number]) =>
    formatTime(new Date(...parts).toISOString(), now, "en-US").replace(/\s/g, " ");
  expect(at(2026, 11, 9, 9)).toBe("9:00 AM");
  expect(at(2026, 11, 8, 9)).toBe("Dec 8, 9:00 AM");
  expect(at(2025, 11, 8, 9)).toBe("Dec 8, 2025, 9:00 AM");
  expect(formatTime("nonsense")).toBe("nonsense");
});

test("diffs are read", () => {
  const diff = "@@ -1,2 +1,2 @@\n a\r\n-b\n+--c\n\\ No newline at end of file\n@@ -9 +9 @@\n \n";
  expect(parseDiff(diff).map(({ kind, text }) => `${kind} ${text}`)).toEqual([
    "same a",
    "removed b",
    "added --c",
    "gap ",
    "same ",
  ]);
  expect(parseDiff("")).toEqual([]);
});

test("memos are read", () => {
  const memo =
    '---\nopen_questions: ["Is: it?"]\nnext: {"suggested_actor":"human","reason":"Check"}\n---\n\nBody\n---\n';
  expect(parseMemo(memo)).toEqual({ body: "Body\n---", openQuestions: ["Is: it?"], next: "Check" });
  const damaged = "---\nopen_questions: [oops\nnext: 4\n---\nBody";
  expect(parseMemo(damaged)).toEqual({ body: "Body", openQuestions: [], next: null });
  expect(parseMemo("Just text").body).toBe("Just text");
});
