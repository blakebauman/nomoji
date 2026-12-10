import type { GraphInfo } from "@nomoji/ipc";
import { expect, test } from "vitest";
import { around, filterGraph, nextNode, type Shown } from "./model";

const GRAPH: GraphInfo = {
  notes: [
    { path: "a.md", tags: ["Work/plans"] },
    { path: "In/b.md", tags: ["work"] },
    { path: "In/c.md", tags: ["workshop"] },
    { path: "d.md", tags: [] },
  ],
  missing: ["Later"],
  links: [
    [0, 1],
    [1, 2],
    [2, 4],
  ],
};
const ALL = { query: "", missing: true, unlinked: true };

const names = ({ nodes }: Shown) => nodes.map(({ name }) => name).join(" ");

/** Each link, by the names of what it links. */
function links({ nodes, links }: Shown): string[] {
  const found = [];
  for (let at = 0; at < links.length; at += 2) {
    found.push(`${nodes[links[at] ?? -1]?.name}-${nodes[links[at + 1] ?? -1]?.name}`);
  }
  return found;
}

test("shows everything", () => {
  const shown = filterGraph(GRAPH, ALL);
  expect(names(shown)).toBe("a b c d Later");
  expect(links(shown)).toEqual(["a-b", "b-c", "c-Later"]);
  expect(shown.nodes.map(({ degree }) => degree)).toEqual([1, 2, 2, 0, 1]);
  expect(shown.nodes.at(-1)?.path).toBeNull();
});

test.each([
  ["in/", "b c Later"],
  ["B MD", "b"],
  ["tag:work", "a b"],
  ["tag:#Work in", "b"],
  ["nothing", ""],
])("filters by %j", (query, expected) => {
  expect(names(filterGraph(GRAPH, { ...ALL, query }))).toBe(expected);
});

test("leaves out notes without links, counting only links that are shown", () => {
  expect(names(filterGraph(GRAPH, { ...ALL, unlinked: false }))).toBe("a b c Later");
  const without = { query: "", missing: false, unlinked: false };
  expect(names(filterGraph(GRAPH, { ...without, query: "c" }))).toBe("");
  expect(names(filterGraph(GRAPH, ALL, new Set(["a.md", "In/b.md"])))).toBe("a b");
});

test("finds what is around a note", () => {
  expect(names(around(GRAPH, "a.md", 1))).toBe("a b");
  expect(names(around(GRAPH, "a.md", 2))).toBe("a b c");
  expect(names(around(GRAPH, "a.md", 3))).toBe("a b c Later");
  expect(names(around(GRAPH, "d.md", 3))).toBe("d");
  expect(names(around(GRAPH, "gone.md", 3))).toBe("");
});

test("arrow keys go to the nearest that way", () => {
  const at = Float32Array.from([0, 0, 10, 1, 20, 0, -5, 30, 3, -8]);
  expect(nextNode(at, 0, 1, 0)).toBe(1);
  expect(nextNode(at, 1, 1, 0)).toBe(2);
  expect(nextNode(at, 0, 0, 1)).toBe(3);
  expect(nextNode(at, 0, 0, -1)).toBe(4);
  expect(nextNode(at, 0, -1, 0)).toBeNull();
});
