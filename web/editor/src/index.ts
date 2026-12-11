import { defaultKeymap, history, historyField, historyKeymap } from "@codemirror/commands";
import { markdown, markdownKeymap, markdownLanguage } from "@codemirror/lang-markdown";
import { languages } from "@codemirror/language-data";
import {
  Compartment,
  EditorState,
  type Extension,
  type StateEffect,
  type Text,
} from "@codemirror/state";
import { EditorView, keymap } from "@codemirror/view";
import { blocks, focusChanged, refreshEmbeds } from "./blocks";
import { codeColors } from "./code";
import { changeBetween, lineSeparator } from "./document";
import { type Format, format, formatKeys } from "./format";
import { formatBar } from "./format-bar";
import { type Highlight, highlightLines, highlights } from "./highlights";
import {
  type Context,
  context,
  type DrawCode,
  type DrawnKind,
  type Embed,
  type Host,
} from "./host";
import { insertHint } from "./insert";
import { followLinks, type Link, type LinkSuggestion, suggestLinks } from "./links";
import { livePreview } from "./live-preview";
import { type Modes, modes } from "./modes";
import { syntax } from "./syntax";
import { theme } from "./theme";

export { type Heading, outline } from "./outline";
export type {
  DrawCode,
  DrawnKind,
  Embed,
  Extension,
  Format,
  Highlight,
  Host,
  Link,
  LinkSuggestion,
  Modes,
};

/** Where the cursor is, how far down the document is scrolled, and what can be undone. */
export interface Place {
  anchor: number;
  head: number;
  scroll: StateEffect<unknown> | null;
  /** What `past` is of. */
  doc: Text;
  past: unknown;
}

export interface EditorOptions {
  parent: HTMLElement;
  doc: string;
  readOnly?: boolean;
  /** Asked again on each change, and by `refresh`. On, if not given. */
  spellCheck?: () => boolean;
  /** Names the editor for assistive technology. */
  label: string;
  /** Called with the whole document after the user edits it. */
  onChange: (doc: string) => void;
  host: Host;
  /** The notes to suggest linking to, best first. */
  suggest: (query: string) => LinkSuggestion[];
  /** Where to start, as `place` gave it. */
  place?: Place;
}

export interface Editor {
  /** Replaces the document without calling `onChange`, keeping the cursor's place. */
  replace(doc: string): void;
  focus(): void;
  place(): Place;
  /** Puts the cursor at the start of a line, counted from 0, and shows it. */
  reveal(line: number): void;
  /** Marks lines, instead of any marked before. The marks stay with their text as it changes. */
  highlight(lines: readonly Highlight[]): void;
  /** Looks again at what comes from outside the document, such as embeds. */
  refresh(): void;
  /** Draws everything again. */
  redraw(): void;
  /** Adds a format to what is selected, or takes it away. */
  format(kind: Format): void;
  show(modes: Modes): void;
  /** Adds to the editor, instead of anything added before. */
  extend(extensions: readonly Extension[]): void;
  destroy(): void;
}

/** What draws some of a note as something else. */
const drawing = new Compartment();
const drawers: Extension = [livePreview, blocks];

/** How a note looks, whether or not it can be edited. */
function rendering(inside: Context, source = false): Extension {
  return [
    context.of(inside),
    followLinks((link) => inside.host.follow(link, inside.from)),
    markdown({
      base: markdownLanguage,
      extensions: syntax,
      codeLanguages: languages,
      addKeymap: false,
    }),
    drawing.of(source ? [] : drawers),
    codeColors,
    theme,
    EditorView.lineWrapping,
  ];
}

/** Shows a note inside another. */
function embedded(outer: Context, parent: HTMLElement, doc: string, from: string): EditorView {
  const inside: Context = {
    ...outer,
    from,
    depth: outer.depth + 1,
    nest: (parent, text, from) => embedded(inside, parent, text, from),
  };
  const extensions = [
    EditorState.readOnly.of(true),
    EditorView.editable.of(false),
    rendering(inside),
  ];
  return new EditorView({ parent, state: EditorState.create({ doc, extensions }) });
}

export function createEditor({
  parent,
  doc,
  readOnly = false,
  spellCheck = () => true,
  label,
  onChange,
  host,
  suggest,
  place,
}: EditorOptions): Editor {
  let replacing = false;
  const added = new Compartment();
  const shown = new Compartment();
  let current: Modes = { focus: false, typewriter: false, source: false };
  let extra: readonly Extension[] = [];
  const outermost: Context = {
    host,
    from: null,
    depth: 0,
    nest: (parent, text, from) => embedded(outermost, parent, text, from),
  };

  const createState = (content: string, start?: { anchor: number; head: number }, past?: unknown) =>
    EditorState.create({
      doc: content,
      ...(start ? { selection: start } : {}),
      extensions: [
        EditorState.lineSeparator.of(lineSeparator(content)),
        history(),
        past ? historyField.init(() => past) : [],
        suggestLinks(suggest),
        formatKeys,
        readOnly ? [] : [formatBar, insertHint],
        shown.of(modes(current)),
        keymap.of([...markdownKeymap, ...historyKeymap, ...defaultKeymap]),
        rendering(outermost, current.source),
        highlights,
        added.of([...extra]),
        readOnly ? [EditorState.readOnly.of(true), EditorView.editable.of(false)] : [],
        EditorView.contentAttributes.of(() => ({
          "aria-label": label,
          spellcheck: String(spellCheck()),
        })),
        EditorView.updateListener.of((update) => {
          if (update.docChanged && !replacing) onChange(update.state.sliceDoc());
        }),
      ],
    });

  let state = createState(doc);
  if (place) {
    const { length } = state.doc;
    const start = { anchor: Math.min(place.anchor, length), head: Math.min(place.head, length) };
    state = createState(doc, start, place.doc.eq(state.doc) ? place.past : undefined);
  }
  const view = new EditorView({
    parent,
    state,
    ...(place?.scroll ? { scrollTo: place.scroll } : {}),
  });

  return {
    replace(next) {
      replacing = true;
      if (lineSeparator(next) === view.state.lineBreak) {
        // Both sides in the editor's own terms, where every line ends with `\n`.
        const before = view.state.doc.toString();
        const after = next.split(view.state.lineBreak).join("\n");
        view.dispatch({ changes: changeBetween(before, after) });
      } else {
        view.setState(createState(next));
      }
      replacing = false;
    },
    focus: () => view.focus(),
    place() {
      const { anchor, head } = view.state.selection.main;
      // One that is hidden is scrolled nowhere.
      const shows = view.scrollDOM.clientHeight > 0;
      const { state } = view;
      const scroll = shows ? view.scrollSnapshot() : null;
      return { anchor, head, scroll, doc: state.doc, past: state.field(historyField) };
    },
    reveal(line) {
      const { doc } = view.state;
      const { from } = doc.line(Math.min(line + 1, doc.lines));
      view.dispatch({
        selection: { anchor: from },
        effects: EditorView.scrollIntoView(from, { y: "center" }),
      });
      view.focus();
    },
    highlight: (lines) => view.dispatch({ effects: highlightLines.of(lines) }),
    refresh: () => view.dispatch({ effects: refreshEmbeds.of(null) }),
    redraw() {
      if (current.source) return;
      view.dispatch({ effects: drawing.reconfigure([]) });
      view.dispatch({ effects: drawing.reconfigure(drawers) });
      view.dispatch({ effects: focusChanged.of(view.hasFocus) });
    },
    format(kind) {
      format(view, kind);
      view.focus();
    },
    show(next) {
      const { source } = current;
      const centered = current.typewriter;
      current = { ...next };
      view.dispatch({ effects: shown.reconfigure(modes(current)) });
      if (source !== current.source) {
        view.dispatch({ effects: drawing.reconfigure(current.source ? [] : drawers) });
        if (!current.source) view.dispatch({ effects: focusChanged.of(view.hasFocus) });
      }
      if (current.typewriter && !centered) {
        const { head } = view.state.selection.main;
        view.dispatch({ effects: EditorView.scrollIntoView(head, { y: "center" }) });
      }
    },
    extend(extensions) {
      extra = extensions;
      view.dispatch({ effects: added.reconfigure([...extra]) });
    },
    destroy: () => view.destroy(),
  };
}
