import { markdown, markdownLanguage } from "@codemirror/lang-markdown";
import { EditorState, type Extension } from "@codemirror/state";
import { expect, test } from "vitest";
import { blocks, refreshEmbeds, shownBlocks } from "./blocks";
import { highlightLines, highlights } from "./highlights";
import { context, type DrawCode } from "./host";
import { syntax } from "./syntax";
import { parsed } from "./testing";

function stateOf(doc: string, extra: Extension = []) {
  const state = parsed(
    EditorState.create({
      doc,
      extensions: [markdown({ base: markdownLanguage, extensions: syntax }), blocks, extra],
    }),
  );
  return state;
}

/** Each widget's kind, with the source it stands for. */
function found(state: EditorState): [string, string][] {
  const widgets: [string, string][] = [];
  shownBlocks(state).between(0, state.doc.length, (from, to, { spec }) => {
    widgets.push([spec.widget.constructor.name, state.sliceDoc(from, to)]);
  });
  return widgets;
}

test("tables, math and embeds that have lines of their own become widgets", () => {
  const doc =
    "text ![[a]]\n\n| a |\n| - |\n| 1 |\n\n$$\nx\n$$\n\n$$y$$\n![[b#c]]\n\n![i](i.png)\n\n![web](https://x.y/i.png)";
  expect(found(stateOf(doc))).toEqual([
    ["TableWidget", "| a |\n| - |\n| 1 |"],
    ["MathWidget", "$$\nx\n$$"],
    ["MathWidget", "$$y$$"],
    ["EmbedWidget", "![[b#c]]"],
    ["EmbedWidget", "![i](i.png)"],
  ]);
});

test.each(["$$ x $$ and more", "$$\nx", "    $$x$$", "```\n![[a]]\n```", "![[a]] text"])(
  "leaves alone: %j",
  (doc) => {
    expect(found(stateOf(doc))).toEqual([]);
  },
);

test("widgets follow edits", () => {
  let state = stateOf("![[a]]\n\ntext");
  state = parsed(state.update({ changes: { from: 0, insert: "new\n\n" } }).state);
  expect(found(state)).toEqual([["EmbedWidget", "![[a]]"]]);
  state = parsed(state.update({ changes: { from: 5, insert: "x" } }).state);
  expect(found(state)).toEqual([]);
});

test("embeds are looked at again, and what agents wrote is marked", () => {
  let state = stateOf("![[a]]\n\n$$x$$", highlights);
  const widgets = () => {
    const found: { version?: number; marked: boolean }[] = [];
    shownBlocks(state).between(0, 99, (_from, _to, { spec }) => {
      found.push(spec.widget);
    });
    return found;
  };
  state = state.update({ effects: refreshEmbeds.of(null) }).state;
  expect(widgets()[0]?.version).toBe(1);
  state = state.update({ effects: highlightLines.of([{ from: 2, to: 3, label: "" }]) }).state;
  expect(widgets().map(({ marked }) => marked)).toEqual([false, true]);
});

test("code blocks become widgets if there is a way to draw them", () => {
  const draw: DrawCode = () => undefined;
  const host = {
    follow() {},
    embed: () => Promise.resolve(null),
    codeBlock: (language: string) => (language === "dot" ? draw : null),
    drawn() {},
    math: () => Promise.reject(),
  };
  const inside = context.of({
    host,
    from: null,
    depth: 0,
    nest: () => {
      throw new Error("nothing is nested");
    },
  });
  const doc = "```Dot x\na\n\nb\n```\n\n```js\nc\n```\n\n~~~dot\n~~~\n\n```dot\nopen";
  const state = stateOf(doc, inside);
  expect(found(state)).toEqual([
    ["CodeWidget", "```Dot x\na\n\nb\n```"],
    ["CodeWidget", "~~~dot\n~~~"],
  ]);
  const sources: string[] = [];
  shownBlocks(state).between(0, doc.length, (_from, _to, { spec }) => {
    sources.push(spec.widget.source);
  });
  expect(sources).toEqual(["a\n\nb", ""]);
});

test("code blocks in lists, quotes and callouts become widgets, with only their own text", () => {
  const draw: DrawCode = () => undefined;
  const host = {
    follow() {},
    embed: () => Promise.resolve(null),
    codeBlock: (language: string) => (language === "dot" ? draw : null),
    drawn() {},
    math: () => Promise.reject(),
  };
  const nest = () => {
    throw new Error("nothing is nested");
  };
  const inside = context.of({ host, from: null, depth: 0, nest });
  const drawn = (doc: string) => {
    const found: [string, string, string][] = [];
    const state = stateOf(doc, inside);
    shownBlocks(state).between(0, doc.length, (_from, _to, { spec }) => {
      found.push([spec.widget.source, spec.widget.inside.indent, spec.widget.inside.class]);
    });
    return found;
  };
  const code = (before: string) =>
    ["```dot", "a", "", "  b", "```"].map((line) => before + line).join("\n");
  expect(drawn(`- one\n${code("  ")}\n- two`)).toEqual([["a\n\n  b", "  ", ""]]);
  expect(drawn(`1. one\n   - two\n\n${code("     ")}`)).toEqual([["a\n\n  b", "     ", ""]]);
  expect(drawn(`${code("> ")}\n> after`)).toEqual([["a\n\n  b", "", "cm-quote"]]);
  const tip = "cm-callout cm-callout-tip";
  expect(drawn(`> [!tip] T\n${code("> ")}\n> after`)).toEqual([["a\n\n  b", "", tip]]);
  expect(drawn(`> [!tip] T\n${code("> ")}\n\nafter`)).toEqual([
    ["a\n\n  b", "", `${tip} cm-callout-end`],
  ]);
  expect(drawn(`> [!tip]\n> - one\n${code(">   ")}\n> x`)).toEqual([["a\n\n  b", "  ", tip]]);
  // That would hide the list's mark.
  expect(drawn("- ```dot\n  a\n  ```")).toEqual([]);
  // Nothing else is drawn in these.
  expect(found(stateOf("- one\n\n  ![[a]]\n\n> $$x$$\n\n$$y$$", inside))).toEqual([
    ["MathWidget", "$$y$$"],
  ]);
});
