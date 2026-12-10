import type { MergeChunk } from "@nomoji/ipc";
import { expect, test } from "vitest";
import { mergedText, nearby } from "./merge";

const chunks: MergeChunk[] = [
  { kind: "merged", text: "a\r\n" },
  { kind: "conflict", now: "now\r\n", after: "after\r\n", before: "before\r\n" },
  { kind: "merged", text: "z" },
];

test("choices make up the text", () => {
  const pick = (choice: Parameters<typeof mergedText>[1][number]) =>
    mergedText(chunks, [undefined, choice, undefined]);
  expect(pick(undefined)).toBe(null);
  expect(pick({ kind: "now" })).toBe("a\r\nnow\r\nz");
  expect(pick({ kind: "before" })).toBe("a\r\nbefore\r\nz");
  expect(pick({ kind: "own", text: "x\ny" })).toBe("a\r\nx\r\ny\r\nz");
  expect(pick({ kind: "own", text: "" })).toBe("a\r\nz");
});

test("nearby lines are found", () => {
  expect(nearby("1\n2\n3\n", "last")).toBe("2\n3");
  expect(nearby("1\r\n2\r\n3", "first")).toBe("1\n2");
});
