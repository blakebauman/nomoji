import { syntaxTree } from "@codemirror/language";
import {
  type EditorState,
  type Extension,
  Prec,
  StateEffect,
  StateField,
  type Text,
  type Transaction,
} from "@codemirror/state";
import { Decoration, type DecorationSet, EditorView, keymap } from "@codemirror/view";
import type { SyntaxNode } from "@lezer/common";
import { calloutAt } from "./callouts";
import { highlights } from "./highlights";
import { context, MAX_DEPTH } from "./host";
import { linkOf } from "./links";
import { TableWidget } from "./table";
import { CodeWidget, EmbedWidget, MathWidget } from "./widgets";

/** Something that shows as a widget unless the cursor is in it. */
interface Block {
  /** The start of its first line and the end of its last. */
  from: number;
  to: number;
  widget: (marked: boolean) => TableWidget | MathWidget | EmbedWidget | CodeWidget;
}

/** Looks again at what embeds show. */
export const refreshEmbeds = StateEffect.define<null>();
export const focusChanged = StateEffect.define<boolean>();

function findBlocks(state: EditorState, version: number): Block[] {
  const { doc } = state;
  const found: Block[] = [];
  const read = (from: number, to: number) => doc.sliceString(from, to);
  const nested = state.facet(context)?.depth ?? 0;
  const cursor = syntaxTree(state).cursor();
  if (!cursor.firstChild()) return found;
  // Only the top level, so that this is quick however much is in each, and code in what can hold it.
  let depth = 0;
  for (;;) {
    const { name, from: start, to: end } = cursor;
    const add = (widget: Block["widget"]) => {
      found.push({ from: doc.lineAt(start).from, to: doc.lineAt(end).to, widget });
    };
    if (name === "FencedCode") {
      const code = drawnCode(state, cursor.node);
      if (code) add(code);
    } else if (depth > 0) {
      // Other things are drawn only at the top level.
    } else if (name === "Table") {
      const source = read(start, end);
      add((marked) => new TableWidget(source, marked));
    } else if (name === "BlockMath") {
      const [open, close] = cursor.node.getChildren("MathMark");
      if (open && close) {
        const source = read(open.to, close.from).trim();
        add((marked) => new MathWidget(source, true, marked));
      }
    } else if (name === "Paragraph" && read(start, start + 2).startsWith("![")) {
      const embed = cursor.node.firstChild;
      if (embed?.from === start && embed.to === end && nested < MAX_DEPTH) {
        const widget = embedWidget(embed, read, true, version);
        if (widget) add(widget);
      }
    }
    if (HOLDS_CODE.has(name) && cursor.firstChild()) {
      depth++;
      continue;
    }
    while (!cursor.nextSibling()) {
      if (depth === 0) return found;
      cursor.parent();
      depth--;
    }
  }
}

/** What else can hold code. */
const HOLDS_CODE = new Set(["Blockquote", "BulletList", "OrderedList", "ListItem"]);

/** A widget for a code block, if there is a way to draw it. */
function drawnCode(state: EditorState, node: SyntaxNode): Block["widget"] | null {
  const { doc } = state;
  const info = node.getChild("CodeInfo");
  const [, close] = node.getChildren("CodeMark");
  // One that is still being written has no end.
  if (!info || !close) return null;
  const language = doc.sliceString(info.from, info.to).split(/\s/)[0] ?? "";
  const draw = state.facet(context)?.host.codeBlock(language.toLowerCase());
  if (!draw) return null;
  if (!node.parent?.parent) {
    const first = doc.lineAt(info.to).to + 1;
    const source = doc.sliceString(first, Math.max(first, doc.lineAt(close.from).from - 1));
    return (marked) => new CodeWidget(source, draw, marked);
  }
  const line = doc.lineAt(node.from);
  const before = line.text.slice(0, node.from - line.from);
  // A widget takes whole lines, and would hide a list's mark.
  if (!/^[\s>]*$/.test(before)) return null;
  // Without what each line starts with, as that is the list's or quote's.
  const source = node
    .getChildren("CodeText")
    .map(({ from, to }) => doc.sliceString(from, to))
    .join("");
  const inside = { indent: before.replace(/>[ \t]?/g, ""), class: quoteClass(doc, node) };
  return (marked) => new CodeWidget(source, draw, marked, inside);
}

/** The classes of the lines of the quote or callout that something is in. */
function quoteClass(doc: Text, node: SyntaxNode): string {
  // One inside another looks like the outer one.
  let quote: SyntaxNode | null = null;
  for (let at = node.parent; at; at = at.parent) if (at.name === "Blockquote") quote = at;
  if (!quote) return "";
  const callout = calloutAt(doc, quote.from);
  if (!callout) return "cm-quote";
  const last = doc.lineAt(quote.to).from <= node.to;
  return last ? `${callout.class} cm-callout-end` : callout.class;
}

/** A widget for an embed, if it leads into the vault. */
export function embedWidget(
  node: Parameters<typeof linkOf>[0],
  read: (from: number, to: number) => string,
  block: boolean,
  version: number,
): ((marked: boolean) => EmbedWidget) | null {
  const link = /^(WikiEmbed|Image)$/.test(node.name) ? linkOf(node, read) : null;
  if (!link) return null;
  // `![[image.png|200]]`
  const width = /\|(\d+)(x\d+)?\]\]$/.exec(read(node.from, node.to))?.[1];
  return (marked) =>
    new EmbedWidget(link, block, width === undefined ? null : Number(width), version, marked);
}

interface Value {
  blocks: Block[];
  tree: ReturnType<typeof syntaxTree>;
  focused: boolean;
  /** Goes up with each `refreshEmbeds`. */
  version: number;
  shown: DecorationSet;
}

function show(state: EditorState, blocks: Block[], focused: boolean): DecorationSet {
  const marks = state.field(highlights, false);
  const ranges = blocks
    .filter(({ from, to }) => {
      const inside = (range: { from: number; to: number }) => range.from <= to && range.to >= from;
      return !focused || !state.selection.ranges.some(inside);
    })
    .map(({ from, to, widget }) => {
      let marked = false;
      marks?.between(from, to, () => {
        marked = true;
        return false;
      });
      return Decoration.replace({ widget: widget(marked), block: true }).range(from, to);
    });
  return Decoration.set(ranges);
}

const field = StateField.define<Value>({
  create(state) {
    const blocks = findBlocks(state, 0);
    const shown = show(state, blocks, false);
    return { blocks, tree: syntaxTree(state), focused: false, version: 0, shown };
  },
  update(value, transaction: Transaction) {
    const { state, startState } = transaction;
    const tree = syntaxTree(state);
    let { blocks, focused, version } = value;
    for (const effect of transaction.effects) {
      if (effect.is(refreshEmbeds)) version++;
      if (effect.is(focusChanged)) focused = effect.value;
    }
    if (transaction.docChanged || tree !== value.tree || version !== value.version) {
      blocks = findBlocks(state, version);
    }
    const same =
      blocks === value.blocks &&
      focused === value.focused &&
      !transaction.selection &&
      state.field(highlights, false) === startState.field(highlights, false);
    const shown = same ? value.shown : show(state, blocks, focused);
    return { blocks, tree, focused, version, shown };
  },
  provide: (field) => EditorView.decorations.from(field, ({ shown }) => shown),
});

/** What shows as a widget now. */
export function shownBlocks(state: EditorState): DecorationSet {
  return state.field(field, false)?.shown ?? Decoration.none;
}

/** How many times embeds have been looked at again. */
export function embedsVersion(state: EditorState): number {
  return state.field(field, false)?.version ?? 0;
}

/** Moves the cursor into the next widget, where it would have gone past. */
function enter(view: EditorView, forward: boolean): boolean {
  const { main } = view.state.selection;
  if (!main.empty) return false;
  const next = view.moveVertically(main, forward).head;
  let target: number | null = null;
  shownBlocks(view.state).between(
    forward ? main.head : Math.min(next, main.head),
    forward ? Math.max(next, main.head) : main.head,
    (from, to) => {
      if (forward ? from <= main.head : to >= main.head) return;
      // Going down, the first. Going up, the last.
      if (!forward) target = view.state.doc.lineAt(to).from;
      else target ??= from;
    },
  );
  if (target === null) return false;
  view.dispatch({ selection: { anchor: target }, scrollIntoView: true });
  return true;
}

/** Shows tables, math, embeds and drawn code. */
export const blocks: Extension = [
  field,
  EditorView.focusChangeEffect.of((_, focusing) => focusChanged.of(focusing)),
  Prec.high(
    keymap.of([
      { key: "ArrowDown", run: (view) => enter(view, true) },
      { key: "ArrowUp", run: (view) => enter(view, false) },
    ]),
  ),
];
