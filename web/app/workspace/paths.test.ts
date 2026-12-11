import { expect, test } from "vitest";
import {
  basename,
  distinguish,
  hiddenExtension,
  join,
  normalize,
  parent,
  rebase,
  splitName,
  title,
  unusedPath,
  within,
} from "./paths";

test("splits and joins paths", () => {
  expect([parent("a/b/c.md"), basename("a/b/c.md")]).toEqual(["a/b", "c.md"]);
  expect([parent("c.md"), basename("c.md")]).toEqual(["", "c.md"]);
  expect([join("", "c.md"), join("a", "c.md")]).toEqual(["c.md", "a/c.md"]);
});

test("a folder does not contain its similarly named neighbor", () => {
  expect(within("a", "a/b.md")).toBe(true);
  expect(within("a", "ab.md")).toBe(false);
  expect(rebase("a/b/c.md", "a/b", "x")).toBe("x/c.md");
  expect(rebase("a/bc.md", "a/b", "x")).toBe("a/bc.md");
});

test("notes hide their extension and other files keep it", () => {
  expect([title("a/Note.md"), hiddenExtension("a/Note.md")]).toEqual(["Note", ".md"]);
  expect([title("a/pic.png"), hiddenExtension("a/pic.png")]).toEqual(["pic.png", ""]);
});

test("new names avoid existing ones, ignoring case", () => {
  expect(unusedPath([], "a", "Untitled", ".md")).toBe("a/Untitled.md");
  expect(unusedPath(["untitled.md", "Untitled 2.md"], "", "Untitled", ".md")).toBe("Untitled 3.md");
});

test("normalize follows dots without hiding that a path leaves the vault", () => {
  expect(normalize("a/./b/../c.md")).toBe("a/c.md");
  expect(normalize("/a.md")).toBe("a.md");
  expect(normalize("a/../../b.md")).toBe("../b.md");
});

test("notes with the same title are told apart by their folders", () => {
  expect(distinguish(["a.md", "Work/Plan.md", "Home/Plan.md"])).toEqual(["", "Work", "Home"]);
  expect(distinguish(["Plan.md", "Home/Plan.md"], "Notes")).toEqual(["Notes", "Home"]);
  expect(distinguish(["A/2026/Plan.md", "B/2026/Plan.md"])).toEqual(["A/…", "B/…"]);
  expect(distinguish(["2026/Plan.md", "B/2026/Plan.md"])).toEqual(["2026", "B/…"]);
});

test("long names keep their ends", () => {
  expect(splitName("Short")).toEqual(["Short", ""]);
  expect(splitName("Meeting notes 2026-12-10").join("")).toBe("Meeting notes 2026-12-10");
  expect(splitName("Meeting notes 2026-12-10")[1]).toBe(" 2026-12-10");
  expect(splitName("Café opening menu season")).toEqual(["Café opening menu season", ""]);
});
