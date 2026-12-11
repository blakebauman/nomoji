import {
  type Completion,
  type CompletionContext,
  type CompletionResult,
  pickedCompletion,
  startCompletion,
} from "@codemirror/autocomplete";
import { Text } from "@codemirror/state";
import { Decoration, type DecorationSet, type EditorView, ViewPlugin } from "@codemirror/view";
import { isPlain } from "./format";

interface Insert {
  name: string;
  /** How it is written in Markdown. */
  hint: string;
  /** What goes before the cursor, and after it. */
  before: string;
  after?: string;
}

const INSERTS: Insert[] = [
  { name: "Heading 1", hint: "#", before: "# " },
  { name: "Heading 2", hint: "##", before: "## " },
  { name: "Heading 3", hint: "###", before: "### " },
  { name: "Bulleted list", hint: "-", before: "- " },
  { name: "Numbered list", hint: "1.", before: "1. " },
  { name: "Task list", hint: "- [ ]", before: "- [ ] " },
  { name: "Table", hint: "| |", before: "| ", after: " |  |\n| --- | --- |\n|  |  |" },
  { name: "Code block", hint: "```", before: "```", after: "\n\n```" },
  { name: "Math block", hint: "$$", before: "$$\n", after: "\n$$" },
  { name: "Quote", hint: ">", before: "> " },
  { name: "Callout", hint: "> [!note]", before: "> [!note] ", after: "\n> " },
  // Three hyphens under text would make it a heading.
  { name: "Divider", hint: "***", before: "***\n" },
  { name: "Link to a note", hint: "[[", before: "[[" },
];

const options: Completion[] = INSERTS.map(({ name, hint, before, after = "" }, at) => ({
  label: name,
  detail: hint,
  // Keeps them in order until something is typed.
  boost: -at,
  apply(view, completion, from, to) {
    // What was typed to ask for this goes as well.
    const start = from - 1;
    const insert = Text.of((before + after).split("\n"));
    view.dispatch({
      changes: { from: start, to, insert },
      selection: { anchor: start + before.length },
      annotations: pickedCompletion.of(completion),
      scrollIntoView: true,
      userEvent: "input.complete",
    });
    if (before === "[[") startCompletion(view);
  },
}));

/** Suggests what to insert after `/` or `@` on a line of its own. */
export function suggestInserts(context: CompletionContext): CompletionResult | null {
  const { from, text } = context.state.doc.lineAt(context.pos);
  const typed = /^\s*[/@]([\p{L}\d ]*)$/u.exec(text);
  if (!typed || context.pos !== from + text.length || isPlain(context.state, context.pos)) {
    return null;
  }
  return { from: context.pos - (typed[1] ?? "").length, options, validFor: /^[\p{L}\d ]*$/u };
}

const hint = Decoration.line({
  class: "cm-hint",
  attributes: { "data-hint": "Type / or @ to insert" },
});

function hints({ state, hasFocus }: EditorView): DecorationSet {
  const { main } = state.selection;
  const line = state.doc.lineAt(main.head);
  if (!hasFocus || state.readOnly || !main.empty || line.length || isPlain(state, main.head)) {
    return Decoration.none;
  }
  return Decoration.set(hint.range(line.from));
}

/** Says on an empty line how to insert something. */
export const insertHint = ViewPlugin.fromClass(
  class {
    decorations: DecorationSet;

    constructor(view: EditorView) {
      this.decorations = hints(view);
    }

    update({
      view,
      docChanged,
      selectionSet,
      focusChanged,
    }: {
      view: EditorView;
      docChanged: boolean;
      selectionSet: boolean;
      focusChanged: boolean;
    }) {
      if (docChanged || selectionSet || focusChanged) this.decorations = hints(view);
    }
  },
  { decorations: (plugin) => plugin.decorations },
);
