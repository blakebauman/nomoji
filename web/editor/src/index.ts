import { defaultKeymap, history, historyKeymap } from "@codemirror/commands";
import { markdown, markdownKeymap, markdownLanguage } from "@codemirror/lang-markdown";
import { EditorState } from "@codemirror/state";
import { EditorView, keymap } from "@codemirror/view";
import { changeBetween, lineSeparator } from "./document";
import { livePreview } from "./live-preview";
import { theme } from "./theme";

export interface EditorOptions {
  parent: HTMLElement;
  doc: string;
  /** Names the editor for assistive technology. */
  label: string;
  /** Called with the whole document after the user edits it. */
  onChange: (doc: string) => void;
}

export interface Editor {
  /** Replaces the document without calling `onChange`, keeping the cursor's place. */
  replace(doc: string): void;
  focus(): void;
  destroy(): void;
}

export function createEditor({ parent, doc, label, onChange }: EditorOptions): Editor {
  let replacing = false;

  const createState = (content: string) =>
    EditorState.create({
      doc: content,
      extensions: [
        EditorState.lineSeparator.of(lineSeparator(content)),
        history(),
        keymap.of([...markdownKeymap, ...historyKeymap, ...defaultKeymap]),
        markdown({ base: markdownLanguage, addKeymap: false }),
        livePreview,
        theme,
        EditorView.lineWrapping,
        EditorView.contentAttributes.of({ "aria-label": label, spellcheck: "true" }),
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
    destroy: () => view.destroy(),
  };
}
