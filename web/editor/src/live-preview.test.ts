import { markdown, markdownLanguage } from "@codemirror/lang-markdown";
import { ensureSyntaxTree } from "@codemirror/language";
import { EditorState } from "@codemirror/state";
import { expect, test } from "vitest";
import { decorate } from "./live-preview";

/** What shows on screen: hidden text removed, and `•`, `☐` or `☑` for widgets. */
function shown(doc: string, cursor: number | null = null): string {
  const state = EditorState.create({
    doc,
    selection: { anchor: cursor ?? 0 },
    extensions: markdown({ base: markdownLanguage }),
  });
  ensureSyntaxTree(state, doc.length, 5000);
  let text = "";
  let at = 0;
  decorate(state, [{ from: 0, to: doc.length }], cursor !== null).between(
    0,
    doc.length,
    (from, to, { spec }) => {
      if (spec.class) return;
      text += doc.slice(at, from);
      if (spec.widget) text += "checked" in spec.widget ? (spec.widget.checked ? "☑" : "☐") : "•";
      at = to;
    },
  );
  return text + doc.slice(at);
}

/** The text each style covers. */
function styled(doc: string): [string, string][] {
  const state = EditorState.create({ doc, extensions: markdown({ base: markdownLanguage }) });
  ensureSyntaxTree(state, doc.length, 5000);
  const found: [string, string][] = [];
  decorate(state, [{ from: 0, to: doc.length }], false).between(
    0,
    doc.length,
    (from, to, value) => {
      if (value.spec.class) {
        const end = to === from ? state.doc.lineAt(from).to : to;
        found.push([value.spec.class, doc.slice(from, end)]);
      }
    },
  );
  return found;
}

test.each([
  ["# Title", "Title"],
  ["Title\n=====", "Title\n"],
  ["*a* **b** ~~c~~ `d`", "a b c d"],
  ["[text](http://a.b 'title')", "text"],
  ["<http://a.b> http://c.d", "http://a.b http://c.d"],
  ["- one\n* two\n1. three", "• one\n• two\n1. three"],
  ["- [ ] todo\n- [x] done", "☐ todo\n☑ done"],
  ["```js\ncode\n```", "js\ncode\n"],
])("hides syntax: %j", (doc, expected) => {
  expect(shown(doc)).toBe(expected);
});

test.each(["[text]", "[[Wikilink]]", "a * b", "snake_case_name", "#tag", "![image](x.png)"])(
  "leaves alone what is not syntax: %j",
  (doc) => {
    expect(shown(doc)).toBe(doc);
  },
);

test("the line with the cursor shows its source and no other does", () => {
  const doc = "# One\n- [ ] *two*\n**three**";
  expect(shown(doc, 0)).toBe("# One\n☐ two\nthree");
  expect(shown(doc, doc.indexOf("two"))).toBe("One\n- [ ] *two*\nthree");
  expect(shown(doc, doc.length)).toBe("One\n☐ two\n**three**");
});

test("styles what it stands for", () => {
  expect(styled("## H\n\n**b** [l](u)")).toEqual([
    ["cm-heading cm-h2", "## H"],
    ["cm-strong", "**b**"],
    ["cm-link", "[l](u)"],
  ]);
});
