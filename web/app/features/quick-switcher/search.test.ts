import { expect, test } from "vitest";
import { search } from "./search";

const find = (query: string, ...paths: string[]) => search(paths, query, 10);

test("ranks the name above the folder, and whole words above parts", () => {
  expect(
    find("plan", "plan/x.md", "a p l a n.md", "explanation.md", "My plan.md", "Plans.md"),
  ).toEqual(["Plans.md", "My plan.md", "explanation.md", "plan/x.md", "a p l a n.md"]);
});

test("every word must match, in any order", () => {
  expect(find("atlas work", "Work/Atlas.md", "Home/Atlas.md")).toEqual(["Work/Atlas.md"]);
});

test("ignores case and accents", () => {
  expect(find("cafe", "Cafe\u0301.md", "Caf\u00e9 two.md")).toHaveLength(2);
  expect(find("CAF\u00c9", "cafe.md")).toHaveLength(1);
});

test("prefers the shorter of equal matches and stops at the limit", () => {
  expect(find("a", "ab c.md", "ab.md")).toEqual(["ab.md", "ab c.md"]);
  expect(search(["a.md", "b.md", "c.md"], " ", 2)).toEqual(["a.md", "b.md"]);
  expect(find("z", "a.md")).toEqual([]);
});
