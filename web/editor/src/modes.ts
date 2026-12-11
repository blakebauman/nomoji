import { EditorState, type Extension, RangeSetBuilder } from "@codemirror/state";
import {
  Decoration,
  type DecorationSet,
  EditorView,
  ViewPlugin,
  type ViewUpdate,
} from "@codemirror/view";

export interface Modes {
  /** Fades all but the paragraph that the cursor is in. */
  focus: boolean;
  /** Keeps the line that the cursor is on in the middle. */
  typewriter: boolean;
  /** Shows the Markdown as it is. */
  source: boolean;
}

const currentLine = Decoration.line({ class: "cm-current" });

/** How far to look for the ends of a paragraph, in lines. */
const FAR = 500;

/** The first and last line of what the selection is in, without a blank line. */
export function paragraph({ doc, selection: { main } }: EditorState): [number, number] {
  let first = doc.lineAt(main.from).number;
  let last = doc.lineAt(main.to).number;
  const blank = (number: number) => !doc.line(number).text.trim();
  if (first === last && blank(first)) return [first, last];
  const [top, bottom] = [Math.max(1, first - FAR), Math.min(doc.lines, last + FAR)];
  while (first > top && !blank(first) && !blank(first - 1)) first--;
  while (last < bottom && !blank(last) && !blank(last + 1)) last++;
  return [first, last];
}

function current({ state, visibleRanges }: EditorView): DecorationSet {
  const { doc } = state;
  const [first, last] = paragraph(state);
  const builder = new RangeSetBuilder<Decoration>();
  for (const { from, to } of visibleRanges) {
    const start = Math.max(first, doc.lineAt(from).number);
    const end = Math.min(last, doc.lineAt(to).number);
    for (let number = start; number <= end; number++) {
      const at = doc.line(number).from;
      builder.add(at, at, currentLine);
    }
  }
  return builder.finish();
}

const focusing: Extension = [
  EditorView.editorAttributes.of({ class: "cm-focusing" }),
  ViewPlugin.fromClass(
    class {
      decorations: DecorationSet;

      constructor(view: EditorView) {
        this.decorations = current(view);
      }

      update({ view, docChanged, selectionSet, viewportChanged }: ViewUpdate) {
        if (docChanged || selectionSet || viewportChanged) this.decorations = current(view);
      }
    },
    { decorations: (plugin) => plugin.decorations },
  ),
];

/** What moves the cursor, other than a click, after which the text should stay put. */
const MOVES = ["input", "delete", "undo", "redo", "move", "select"];

const centering: Extension = [
  EditorView.editorAttributes.of({ class: "cm-typewriter" }),
  EditorState.transactionExtender.of((transaction) => {
    if (!transaction.selection && !transaction.docChanged) return null;
    if (transaction.isUserEvent("select.pointer")) return null;
    if (!MOVES.some((event) => transaction.isUserEvent(event))) return null;
    const { head } = transaction.newSelection.main;
    return { effects: EditorView.scrollIntoView(head, { y: "center" }) };
  }),
];

export function modes({ focus, typewriter, source }: Modes): Extension {
  return [
    focus ? focusing : [],
    typewriter ? centering : [],
    source ? EditorView.editorAttributes.of({ class: "cm-source" }) : [],
  ];
}
