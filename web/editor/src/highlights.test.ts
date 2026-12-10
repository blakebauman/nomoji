import { EditorState } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { expect, test } from "vitest";
import { highlightLines, highlights } from "./highlights";

function marked(state: EditorState): string[] {
  const lines: string[] = [];
  for (const source of state.facet(EditorView.decorations)) {
    if (typeof source === "function") continue;
    source.between(0, state.doc.length, (from) => {
      lines.push(state.doc.lineAt(from).text);
    });
  }
  return lines;
}

test("marks stay with their lines", () => {
  let state = EditorState.create({ doc: "a\nb\nc\nd", extensions: highlights });
  const label = "x";
  const effects = highlightLines.of([
    { from: 3, to: 99, label },
    { from: 1, to: 2, label },
    { from: 1, to: 2, label },
  ]);
  state = state.update({ effects }).state;
  expect(marked(state)).toEqual(["b", "d"]);
  state = state.update({ changes: { from: 0, insert: "new\n" } }).state;
  expect(marked(state)).toEqual(["b", "d"]);
  state = state.update({ effects: highlightLines.of([]) }).state;
  expect(marked(state)).toEqual([]);
});
