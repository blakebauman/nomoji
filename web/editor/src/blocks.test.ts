import { markdown, markdownLanguage } from "@codemirror/lang-markdown";
import { ensureSyntaxTree } from "@codemirror/language";
import { EditorState, type Extension } from "@codemirror/state";
import { expect, test } from "vitest";
import { blocks, refreshEmbeds, shownBlocks } from "./blocks";
import { highlightLines, highlights } from "./highlights";
import { syntax } from "./syntax";

function stateOf(doc: string, extra: Extension = []) {
  const state = EditorState.create({
    doc,
    extensions: [markdown({ base: markdownLanguage, extensions: syntax }), blocks, extra],
  });
  ensureSyntaxTree(state, doc.length, 5000);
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
  state = state.update({ changes: { from: 0, insert: "new\n\n" } }).state;
  expect(found(state)).toEqual([["EmbedWidget", "![[a]]"]]);
  state = state.update({ changes: { from: 5, insert: "x" } }).state;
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

test("a long note can be typed in quickly", () => {
  const part = "# Heading\n\nSome *text* with a [[link]].\n\n| a | b |\n| - | - |\n| 1 | 2 |\n\n";
  let state = stateOf(part.repeat(2000));
  ensureSyntaxTree(state, state.doc.length, 10_000);
  const start = performance.now();
  for (let count = 0; count < 50; count++) {
    state = state.update({ changes: { from: 11, insert: "x" }, selection: { anchor: 12 } }).state;
  }
  // Of the 16 ms there are, much must be left for drawing. This has room for a slow computer.
  expect((performance.now() - start) / 50).toBeLessThan(16);
});
