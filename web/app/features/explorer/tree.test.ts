import { expect, test } from "vitest";
import { groupByFolder, typeAhead, visibleRows } from "./tree";

const file = (path: string) => ({ path, folder: false });
const folder = (path: string) => ({ path, folder: true });

const children = groupByFolder([
  file("Note 10.md"),
  file("note 2.md"),
  folder("z"),
  file("z/inside.md"),
  folder("z/deep"),
  file("z/deep/deeper.md"),
]);

test("folders come first and numbers sort by value", () => {
  const rows = visibleRows(children, () => false);
  expect(rows.map((row) => row.path)).toEqual(["z", "note 2.md", "Note 10.md"]);
});

test("a folder's contents show only when every folder above is expanded", () => {
  const show = (...open: string[]) =>
    visibleRows(children, (path) => open.includes(path)).map((row) => [row.path, row.level]);
  expect(show("z/deep")).toHaveLength(3);
  expect(show("z", "z/deep").slice(0, 4)).toEqual([
    ["z", 1],
    ["z/deep", 2],
    ["z/deep/deeper.md", 3],
    ["z/inside.md", 2],
  ]);
});

test("typing a letter cycles through matching names", () => {
  const rows = visibleRows(children, () => false);
  expect(typeAhead(rows, 0, "N")?.path).toBe("note 2.md");
  expect(typeAhead(rows, 1, "n")?.path).toBe("Note 10.md");
  expect(typeAhead(rows, 2, "n")?.path).toBe("note 2.md");
  expect(typeAhead(rows, 0, "x")).toBeUndefined();
});
