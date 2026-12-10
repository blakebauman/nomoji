import {
  autocompletion,
  type CompletionContext,
  type CompletionResult,
  pickedCompletion,
} from "@codemirror/autocomplete";
import { syntaxTree } from "@codemirror/language";
import { type EditorState, type Extension, Prec } from "@codemirror/state";
import { EditorView, keymap } from "@codemirror/view";
import type { SyntaxNode } from "@lezer/common";
import { suggestInserts } from "./insert";

/** A link to something in the vault. */
export interface Link {
  /** The destination, which can end with `#heading` or `#^block`. */
  target: string;
  /** Whether it is a `[[wikilink]]`. */
  wiki: boolean;
}

/** A note to suggest linking to. */
export interface LinkSuggestion {
  title: string;
  /** Tells apart notes with the same title. */
  detail: string;
  /** What to put between the brackets. */
  target: string;
}

/** Where a link or embed leads, if that is into the vault. `read` gets the source of a part. */
export function linkOf(node: SyntaxNode, read: (from: number, to: number) => string): Link | null {
  const text = (name: string) => {
    const child = node.getChild(name);
    return child ? read(child.from, child.to).trim() : "";
  };
  if (node.name === "WikiLink" || node.name === "WikiEmbed") {
    // Tables need the bar escaped.
    return { target: text("WikiLinkTarget").replace(/\\$/, "").trim(), wiki: true };
  }
  const url = text("URL").replace(/^<(.*)>$/, "$1");
  if (!url || /^([a-z][a-z0-9+.-]*:|\/\/)/i.test(url)) return null;
  try {
    return { target: decodeURIComponent(url), wiki: false };
  } catch {
    return { target: url, wiki: false };
  }
}

/** The link that covers `pos`, if it leads into the vault. */
export function linkAt(state: EditorState, pos: number): Link | null {
  for (const side of [1, -1] as const) {
    for (
      let node: SyntaxNode | null = syntaxTree(state).resolveInner(pos, side);
      node;
      node = node.parent
    ) {
      if (/^(Wiki)?(Link|Embed|Image)$/.test(node.name)) {
        return linkOf(node, (from, to) => state.sliceDoc(from, to));
      }
    }
  }
  return null;
}

/** Lets people follow links, by clicking or with the keyboard. */
export function followLinks(follow: (link: Link) => void): Extension {
  let pressed: Link | null = null;

  /** The link under the pointer, unless this is a click to edit its text. */
  const linkUnder = (event: MouseEvent, view: EditorView): Link | null => {
    const element = event.target instanceof Element && event.target.closest(".cm-link");
    if (!element || event.button !== 0 || event.shiftKey || event.altKey) return null;
    const pos = view.posAtCoords(event);
    if (pos === null) return null;
    const line = view.state.doc.lineAt(pos);
    const editing =
      view.hasFocus &&
      view.state.selection.ranges.some(({ from, to }) => from <= line.to && to >= line.from);
    return editing && !event.metaKey && !event.ctrlKey ? null : linkAt(view.state, pos);
  };

  return [
    EditorView.domEventHandlers({
      mousedown(event, view) {
        pressed = linkUnder(event, view);
        // Moving the cursor here would turn the link back into source.
        if (pressed) event.preventDefault();
        return pressed !== null;
      },
      click() {
        if (pressed) follow(pressed);
        const followed = pressed !== null;
        pressed = null;
        return followed;
      },
    }),
    Prec.high(
      keymap.of([
        {
          key: "Mod-Enter",
          run({ state }) {
            const link = linkAt(state, state.selection.main.head);
            if (link) follow(link);
            return link !== null;
          },
        },
      ]),
    ),
  ];
}

/** Suggests notes after `[[`, and what to insert after `/`. */
export function suggestLinks(suggest: (query: string) => LinkSuggestion[]): Extension {
  const source = (context: CompletionContext): CompletionResult | null => {
    const typed = context.matchBefore(/\[\[[^[\]|#\n]*$/);
    if (!typed || /Code/.test(syntaxTree(context.state).resolveInner(context.pos, -1).name)) {
      return null;
    }
    return {
      from: typed.from + 2,
      filter: false,
      options: suggest(typed.text.slice(2)).map(({ title, detail, target }) => ({
        label: title,
        detail,
        apply(view, completion, from, to) {
          const closed = view.state.sliceDoc(to, to + 2) === "]]";
          view.dispatch({
            changes: { from, to, insert: closed ? target : `${target}]]` },
            selection: { anchor: from + target.length + 2 },
            annotations: pickedCompletion.of(completion),
          });
        },
      })),
    };
  };
  return autocompletion({ override: [source, suggestInserts], icons: false, interactionDelay: 0 });
}
