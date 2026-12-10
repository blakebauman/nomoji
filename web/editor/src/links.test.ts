import { markdown, markdownLanguage } from "@codemirror/lang-markdown";
import { ensureSyntaxTree } from "@codemirror/language";
import { EditorState } from "@codemirror/state";
import { expect, test } from "vitest";
import { linkAt } from "./links";
import { syntax } from "./syntax";

/** The link at the `^` in `doc`. */
function at(doc: string) {
  const pos = doc.indexOf("^");
  const state = EditorState.create({
    doc: doc.replace("^", ""),
    extensions: markdown({ base: markdownLanguage, extensions: syntax }),
  });
  ensureSyntaxTree(state, doc.length, 5000);
  return linkAt(state, pos);
}

test("finds the link the cursor is in", () => {
  expect(at("a [[b c#d|e^]] f")).toEqual({ target: "b c#d", wiki: true });
  expect(at("^[[b]]")).toEqual({ target: "b", wiki: true });
  expect(at("[[b]]^")).toEqual({ target: "b", wiki: true });
  expect(at("| a |\n| - |\n| [[b\\|^c]] |")).toEqual({ target: "b", wiki: true });
  expect(at("[**t^**](a%20b.md)")).toEqual({ target: "a b.md", wiki: false });
  expect(at("[t^](<a b.md>)")).toEqual({ target: "a b.md", wiki: false });
});

test("leaves other links alone", () => {
  expect(at("[t^](https://example.com)")).toBeNull();
  expect(at("plain^ [[b]]")).toBeNull();
  expect(at("`[[b^]]`")).toBeNull();
  expect(at("[t^]")).toBeNull();
});
