import { describe, expect, test } from "vitest";
import { describeStep, describeWants, idFor, linesOf, shell } from "./agent";

describe("agents", () => {
  test("ids come from names", () => {
    expect(idFor("Fact Checker!", [])).toBe("fact-checker");
    expect(idFor("Fact checker", ["fact-checker", "fact-checker-2"])).toBe("fact-checker-3");
    expect(idFor("Élan", [])).toBe("elan");
    expect(idFor("研究", [])).toBe("agent");
  });

  test("lines", () => {
    expect(linesOf(" a/** \n\nb\r\n")).toEqual(["a/**", "b"]);
  });

  test("what they do", () => {
    const step = { kind: "tool", about: "Notes/Plan.md", error: null } as const;
    expect(describeStep({ ...step, name: "edit_note" })).toBe("Edited Plan");
    expect(describeStep({ ...step, name: "get_tags", about: null })).toBe("Looked at the tags");
    expect(describeStep({ ...step, name: "search", about: "a.md" })).toBe("Searched for “a.md”");
    const change = { kind: "renamed", path: "b.md", from: "a.md", diff: null } as const;
    expect(describeWants({ kind: "change", turn: "", change })).toBe("Wants to move a.md to b.md");
  });

  test("quoting", () => {
    expect(shell(["a", "/My Notes", "it's"], false)).toBe("a '/My Notes' 'it'\\''s'");
    expect(shell(["a", "C:\\My Notes"], true)).toBe('a "C:\\My Notes"');
    expect(shell(["$(rm)"], false)).toBe("'$(rm)'");
  });
});
