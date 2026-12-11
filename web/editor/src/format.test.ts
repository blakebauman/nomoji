import { markdown, markdownLanguage } from "@codemirror/lang-markdown";
import { EditorState } from "@codemirror/state";
import { expect, test } from "vitest";
import { applyFormat, canFormat, type Format, hasFormat } from "./format";
import { syntax } from "./syntax";
import { parsed } from "./testing";

/** `‹` and `›` are the ends of the selection, or `¦` is the cursor. */
function state(text: string): EditorState {
  const from = text.search(/[‹¦]/);
  const to = text.includes("›") ? text.indexOf("›") - 1 : from;
  return parsed(
    EditorState.create({
      doc: text.replace(/[‹›¦]/g, ""),
      selection: { anchor: from, head: to },
      extensions: markdown({ base: markdownLanguage, extensions: syntax }),
    }),
  );
}

function after(text: string, format: Format): string {
  const before = state(text);
  const next = before.update(applyFormat(before, format) ?? {}).state;
  const { from, to, empty } = next.selection.main;
  const doc = next.doc.toString();
  if (empty) return `${doc.slice(0, from)}¦${doc.slice(from)}`;
  return `${doc.slice(0, from)}‹${doc.slice(from, to)}›${doc.slice(to)}`;
}

test.each<[string, Format, string]>([
  ["a ‹word› b", "bold", "a **‹word›** b"],
  ["a **‹word›** b", "bold", "a ‹word› b"],
  ["a ‹**word**› b", "bold", "a ‹word› b"],
  ["a **‹word›** b", "italic", "a ***‹word›*** b"],
  ["a ***‹word›*** b", "bold", "a *‹word›* b"],
  ["a ‹one ›b", "strike", "a ~~‹one›~~ b"],
  ["wo¦rd", "code", "`wo¦rd`"],
  ["a ¦", "bold", "a **¦**"],
  ["‹a **b** c›", "bold", "**‹a b c›**"],
  ["‹- one\n- two›", "bold", "- **‹one**\n- **two›**"],
  ["‹x›", "math", "$‹x›$"],
  ["a ‹word› b", "link", "a [word](¦) b"],
  ["[‹word›](b.md)", "link", "‹word›"],
  ["‹https://a.com›", "link", "[¦](https://a.com)"],
  ["‹**a** `b` [c](d)›", "clear", "‹a b c›"],
])("%s, %s", (before, format, result) => {
  expect(after(before, format)).toBe(result);
});

test("nothing is formatted in code or properties", () => {
  expect(canFormat(state("```\n‹code›\n```"))).toBe(false);
  expect(canFormat(state("---\n‹a: b›\n---\n"))).toBe(false);
  expect(after("```\n‹code›\n```", "bold")).toBe("```\n‹code›\n```");
});

test("knows what is formatted", () => {
  expect(hasFormat(state("a **‹word›** b"), "bold")).toBe(true);
  expect(hasFormat(state("a **‹word›** b"), "italic")).toBe(false);
  expect(hasFormat(state("‹a **word**›"), "bold")).toBe(false);
});
