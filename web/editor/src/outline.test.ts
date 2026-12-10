import { expect, test } from "vitest";
import { outline } from "./outline";

const list = (doc: string) => outline(doc).map(({ level, text, line }) => [level, text, line]);

test("headings are found where they are", () => {
  expect(list("# One\n\ntext\n\n### Three ###\nTwo\n---\n")).toEqual([
    [1, "One", 0],
    [3, "Three", 4],
    [2, "Two", 5],
  ]);
  expect(list("a\r\n\r\n# B\r\n")).toEqual([[1, "B", 2]]);
});

test("what only looks like a heading is not one", () => {
  expect(list("---\ntitle: x\n# no\n---\n\n```\n# no\n```\n\n#no\n\n#\n")).toEqual([]);
});

test("headings show without their markup", () => {
  expect(list("# **Bold** [a](b.md) [[Note]] [[Note|other]] `code`")).toEqual([
    [1, "Bold a Note other code", 0],
  ]);
});
