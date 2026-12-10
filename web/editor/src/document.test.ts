import { EditorState } from "@codemirror/state";
import { expect, test } from "vitest";
import { changeBetween, lineSeparator } from "./document";

test.each([
  "",
  "one\ntwo\n",
  "one\r\ntwo\r\n",
  "mixed\r\none\n",
  "\nfirst\r\n",
  "lone\rreturn\r\n",
  "a\r\n\r\nb",
  "\r\n",
])("line endings survive a trip through the editor: %j", (doc) => {
  const extensions = EditorState.lineSeparator.of(lineSeparator(doc));
  expect(EditorState.create({ doc, extensions }).sliceDoc()).toBe(doc);
});

test.each([
  ["", "a"],
  ["a", ""],
  ["abc", "abxc"],
  ["aaa", "aa"],
  ["same", "same"],
  ["one two", "one three"],
])("the change from %j to %j is applied exactly", (before, after) => {
  const { from, to, insert } = changeBetween(before, after);
  expect(before.slice(0, from) + insert + before.slice(to)).toBe(after);
});
