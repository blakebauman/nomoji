import { ensureSyntaxTree, syntaxTree } from "@codemirror/language";
import {
  type ChangeSpec,
  EditorSelection,
  type EditorState,
  type Extension,
  Prec,
  type SelectionRange,
  type TransactionSpec,
} from "@codemirror/state";
import { type EditorView, keymap } from "@codemirror/view";
import type { SyntaxNode } from "@lezer/common";
import { frontmatterEnd } from "./live-preview";

export type Format = "bold" | "italic" | "strike" | "code" | "math" | "link" | "clear";

interface Wrap {
  /** What the parser calls text with it. */
  node: string;
  /** What the parser calls the marks around that. */
  mark: string;
  text: string;
}

const WRAPS: Record<Exclude<Format, "clear" | "link">, Wrap> = {
  bold: { node: "StrongEmphasis", mark: "EmphasisMark", text: "**" },
  italic: { node: "Emphasis", mark: "EmphasisMark", text: "*" },
  strike: { node: "Strikethrough", mark: "StrikethroughMark", text: "~~" },
  code: { node: "InlineCode", mark: "CodeMark", text: "`" },
  math: { node: "InlineMath", mark: "MathMark", text: "$" },
};
const LINK = { node: "Link", mark: "LinkMark" };
const ALL = [...Object.values(WRAPS), LINK];

interface Span {
  from: number;
  to: number;
}

/** What starts a line that isn't part of its text: list marks, `#`, `>`, and so on. */
const PREFIX = /^\s*(?:>\s?)*(?:(?:[-*+]|\d+[.)])\s+(?:\[[ xX]\]\s+)?|#{1,6}\s+)?/;

/** More than this is not looked through as the selection changes. */
const LONG = 10_000;

function treeTo(state: EditorState, pos: number) {
  return ensureSyntaxTree(state, pos, 100) ?? syntaxTree(state);
}

/** Whether Markdown means nothing at `pos`, as in code. */
export function isPlain(state: EditorState, pos: number): boolean {
  if (pos < frontmatterEnd(state)) return true;
  for (
    let node: SyntaxNode | null = treeTo(state, pos).resolveInner(pos, -1);
    node;
    node = node.parent
  ) {
    if (/^(FencedCode|CodeBlock|BlockMath|HTMLBlock)$/.test(node.name)) return true;
  }
  return false;
}

/** The text to format: what is selected of each line, or the word that the cursor is in. */
function pieces(state: EditorState, { from, to, empty, head }: SelectionRange): Span[] {
  if (empty) {
    if (isPlain(state, head)) return [];
    const word = state.wordAt(head);
    return [word ? { from: word.from, to: word.to } : { from: head, to: head }];
  }
  const found: Span[] = [];
  for (let at = from; at <= to; ) {
    const line = state.doc.lineAt(at);
    at = line.to + 1;
    const prefix = PREFIX.exec(line.text)?.[0].length ?? 0;
    const start = Math.max(from, line.from + prefix);
    const text = state.sliceDoc(start, Math.min(to, line.to));
    if (start > line.to || !text.trim() || isPlain(state, start + 1)) continue;
    const before = text.length - text.trimStart().length;
    found.push({ from: start + before, to: start + before + text.trim().length });
  }
  return found;
}

/** The nodes of a kind that share text with `span`. */
function nodesIn(state: EditorState, name: string, { from, to }: Span): SyntaxNode[] {
  const found: SyntaxNode[] = [];
  treeTo(state, to).iterate({
    from,
    to,
    enter({ node }) {
      const shares =
        from === to ? node.from < from && node.to > to : node.from < to && node.to > from;
      if (node.name === name && shares) found.push(node);
    },
  });
  return found;
}

/** What to take out so that `node` is only its text. */
function marksOf(node: SyntaxNode, mark: string): Span[] {
  const marks = node.getChildren(mark);
  const [open] = marks;
  // A link's address goes as well.
  const close = node.name === "Link" ? marks[1] : marks.at(-1);
  if (!open || !close || open === close) return [];
  const to = node.name === "Link" ? node.to : close.to;
  return [
    { from: open.from, to: open.to },
    { from: close.from, to },
  ];
}

const covers = (node: Span, span: Span) => node.from <= span.from && node.to >= span.to;

/** Whether all that is selected has a format. */
export function hasFormat(state: EditorState, format: Format): boolean {
  const { main } = state.selection;
  if (format === "clear" || main.to - main.from > LONG) return false;
  const { node } = format === "link" ? LINK : WRAPS[format];
  const spans = pieces(state, main);
  return (
    spans.length > 0 &&
    spans.every((span) => nodesIn(state, node, span).some((found) => covers(found, span)))
  );
}

/** Whether there is anything that can be formatted where the selection starts. */
export function canFormat(state: EditorState): boolean {
  const { main, ranges } = state.selection;
  if (state.readOnly || ranges.length > 1) return false;
  const to = Math.min(main.to, main.from + LONG);
  return pieces(state, EditorSelection.range(main.from, to)).length > 0;
}

/** Adds a format to what is selected, or takes it away if all of that has it. */
export function applyFormat(state: EditorState, format: Format): TransactionSpec | null {
  const { main } = state.selection;
  const spans = pieces(state, main);
  if (state.readOnly || !spans.length) return null;
  const deletions = new Map<number, Span>();
  const remove = (node: SyntaxNode, mark: string) => {
    for (const span of marksOf(node, mark)) deletions.set(span.from, span);
  };
  const inserts: { from: number; insert: string }[] = [];
  let cursor: number | null = null;

  if (format === "clear") {
    for (const { node, mark } of ALL) {
      for (const span of spans) for (const found of nodesIn(state, node, span)) remove(found, mark);
    }
  } else if (format === "link") {
    const [span] = spans;
    if (!span) return null;
    const links = nodesIn(state, LINK.node, span);
    if (links.length) for (const link of links) remove(link, LINK.mark);
    else {
      const text = state.sliceDoc(span.from, span.to);
      const address = /^(https?:\/\/|mailto:)\S+$/i.test(text);
      inserts.push({ from: span.from, insert: address ? "[](" : "[" });
      inserts.push({ from: span.to, insert: address ? ")" : "]()" });
      // Where there is something left to write.
      cursor = address || !text ? span.from + 1 : span.to + 3;
    }
  } else {
    const { node, mark, text } = WRAPS[format];
    const on = hasFormat(state, format);
    for (const span of spans) {
      const nodes = nodesIn(state, node, span);
      for (const found of nodes) remove(found, mark);
      if (on) continue;
      const from = Math.min(span.from, ...nodes.map((found) => found.from));
      const to = Math.max(span.to, ...nodes.map((found) => found.to));
      if (from === to) {
        inserts.push({ from, insert: text + text });
        cursor = from + text.length;
      } else inserts.push({ from, insert: text }, { from: to, insert: text });
    }
  }
  if (!deletions.size && !inserts.length) return null;
  const specs: ChangeSpec[] = [...deletions.values(), ...inserts];
  const changes = state.changes(specs);
  // Without any spaces around it, which would be outside the marks.
  const start = changes.mapPos(spans[0]?.from ?? main.from, 1);
  const end = changes.mapPos(spans.at(-1)?.to ?? main.to, -1);
  const selection =
    cursor !== null
      ? EditorSelection.cursor(cursor)
      : main.empty
        ? EditorSelection.cursor(changes.mapPos(main.head, main.head === spans[0]?.to ? -1 : 1))
        : EditorSelection.range(
            ...(main.anchor < main.head ? ([start, end] as const) : ([end, start] as const)),
          );
  return { changes, selection, scrollIntoView: true, userEvent: "input.format" };
}

export function format(view: EditorView, kind: Format): boolean {
  const spec = applyFormat(view.state, kind);
  if (spec) view.dispatch(spec);
  return spec !== null;
}

const KEYS: [string, Format][] = [
  ["Mod-b", "bold"],
  ["Mod-i", "italic"],
  ["Mod-Shift-x", "strike"],
  ["Mod-k", "link"],
];

export const formatKeys: Extension = Prec.high(
  keymap.of(
    KEYS.map(([key, kind]) => ({
      key,
      run(view) {
        format(view, kind);
        // Otherwise the key would do something else where nothing can be formatted.
        return true;
      },
    })),
  ),
);
