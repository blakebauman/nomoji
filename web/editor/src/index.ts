import { defaultKeymap, history, historyKeymap } from "@codemirror/commands";
import { markdown, markdownKeymap, markdownLanguage } from "@codemirror/lang-markdown";
import { EditorState } from "@codemirror/state";
import { EditorView, keymap } from "@codemirror/view";
import { changeBetween, lineSeparator } from "./document";
import { type Highlight, highlightLines, highlights } from "./highlights";
import { followLinks, type Link, type LinkSuggestion, suggestLinks } from "./links";
import { livePreview } from "./live-preview";
import { syntax } from "./syntax";
import { theme } from "./theme";

export type { Highlight, Link, LinkSuggestion };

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
  onFollow: (link: Link) => void;
  /** The notes to suggest linking to, best first. */
  suggest: (query: string) => LinkSuggestion[];
}

export interface Editor {
  /** Replaces the document without calling `onChange`, keeping the cursor's place. */
  replace(doc: string): void;
  focus(): void;
  /** Puts the cursor at the start of a line, counted from 0, and shows it. */
  reveal(line: number): void;
  /** Marks lines, instead of any marked before. The marks stay with their text as it changes. */
  highlight(lines: readonly Highlight[]): void;
  /** Looks again at what comes from outside the document. */
  refresh(): void;
  destroy(): void;
}

export function createEditor({
  parent,
  doc,
  readOnly = false,
  spellCheck = () => true,
  label,
  onChange,
  onFollow,
  suggest,
}: EditorOptions): Editor {
  let replacing = false;

  const createState = (content: string) =>
    EditorState.create({
      doc: content,
      extensions: [
        EditorState.lineSeparator.of(lineSeparator(content)),
        history(),
        followLinks(onFollow),
        suggestLinks(suggest),
        keymap.of([...markdownKeymap, ...historyKeymap, ...defaultKeymap]),
        markdown({ base: markdownLanguage, extensions: syntax, addKeymap: false }),
        livePreview,
        highlights,
        readOnly ? [EditorState.readOnly.of(true), EditorView.editable.of(false)] : [],
        theme,
        EditorView.lineWrapping,
        EditorView.contentAttributes.of(() => ({
          "aria-label": label,
          spellcheck: String(spellCheck()),
        })),
        EditorView.updateListener.of((update) => {
          if (update.docChanged && !replacing) onChange(update.state.sliceDoc());
        }),
      ],
    });

  const view = new EditorView({ parent, state: createState(doc) });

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
    refresh: () => view.dispatch({}),
    destroy: () => view.destroy(),
  };
}
