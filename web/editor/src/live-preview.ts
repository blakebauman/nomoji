import { syntaxTree } from "@codemirror/language";
import type { EditorState, Range, Text } from "@codemirror/state";
import {
  Decoration,
  type DecorationSet,
  type EditorView,
  ViewPlugin,
  type ViewUpdate,
  WidgetType,
} from "@codemirror/view";
import { embedsVersion, embedWidget, shownBlocks } from "./blocks";
import { MathWidget } from "./widgets";

const hidden = Decoration.replace({});

const spans: Record<string, Decoration> = Object.fromEntries(
  Object.entries({
    Emphasis: "cm-em",
    StrongEmphasis: "cm-strong",
    Strikethrough: "cm-strike",
    InlineCode: "cm-code",
    Link: "cm-link",
    Autolink: "cm-link",
    URL: "cm-link",
    WikiLink: "cm-link",
    WikiEmbed: "cm-link",
    Hashtag: "cm-tag",
  }).map(([node, name]) => [node, Decoration.mark({ class: name })]),
);

const headings: Record<string, Decoration> = Object.fromEntries(
  [1, 2, 3, 4, 5, 6].flatMap((level) => {
    const line = Decoration.line({ class: `cm-heading cm-h${level}` });
    return [
      [`ATXHeading${level}`, line],
      [`SetextHeading${level}`, line],
    ];
  }),
);

const quoteLine = Decoration.line({ class: "cm-quote" });
const ruleLine = Decoration.line({ class: "cm-rule" });
const frontmatterLine = Decoration.line({ class: "cm-frontmatter" });
const mathLine = Decoration.line({ class: "cm-mathblock" });
const tableLine = Decoration.line({ class: "cm-tableblock" });

/** The kinds of callout that look alike. Others look like a note. */
const CALLOUTS: Record<string, string> = Object.fromEntries(
  Object.entries({
    tip: "tip hint important success check done",
    warning: "warning caution attention question help faq",
    danger: "danger error bug failure fail missing",
    example: "example",
    quote: "quote cite",
  }).flatMap(([look, names]) => names.split(" ").map((name) => [name, look])),
);

/** What `> [!type] Title` names a callout that has no title. */
class CalloutName extends WidgetType {
  constructor(readonly name: string) {
    super();
  }

  override eq(other: CalloutName) {
    return other.name === this.name;
  }

  override toDOM() {
    const element = document.createElement("span");
    element.textContent = this.name.charAt(0).toUpperCase() + this.name.slice(1).toLowerCase();
    return element;
  }
}

const IMAGE = /\.(png|jpe?g|gif|webp|avif|bmp|svg)$/i;

/** How far into a note to look for the end of its frontmatter. */
const FRONTMATTER_LINES = 200;

/** Where the frontmatter ends, or 0 if there is none. */
export function frontmatterEnd({ doc }: { doc: Text }): number {
  if (doc.line(1).text.trimEnd() !== "---") return 0;
  for (let number = 2; number <= Math.min(doc.lines, FRONTMATTER_LINES); number++) {
    const line = doc.line(number);
    if (line.text.trimEnd() === "---") return line.to;
  }
  return 0;
}

const codeLine = Decoration.line({ class: "cm-codeblock" });
const codeStart = Decoration.line({ class: "cm-codeblock-start" });
const codeEnd = Decoration.line({ class: "cm-codeblock-end" });

class Bullet extends WidgetType {
  override toDOM() {
    const bullet = document.createElement("span");
    bullet.className = "cm-bullet";
    bullet.textContent = "•";
    return bullet;
  }

  override eq() {
    return true;
  }
}

class Checkbox extends WidgetType {
  constructor(
    readonly checked: boolean,
    readonly editable: boolean,
  ) {
    super();
  }

  override eq(other: Checkbox) {
    return other.checked === this.checked && other.editable === this.editable;
  }

  override toDOM(view: EditorView) {
    const box = document.createElement("input");
    box.type = "checkbox";
    box.className = "cm-checkbox";
    box.checked = this.checked;
    box.disabled = !this.editable;
    box.setAttribute("aria-label", "Task done");
    // Keep the cursor where it is, so that the line does not turn back into source.
    box.addEventListener("mousedown", (event) => event.preventDefault());
    box.addEventListener("click", (event) => {
      event.preventDefault();
      // The box covers the list mark too, so find the brackets after it.
      const start = view.posAtDOM(box);
      const line = view.state.doc.lineAt(start);
      const mark = line.text.slice(start - line.from).search(/\[[ xX]\]/);
      if (mark < 0) return;
      const at = start + mark + 1;
      view.dispatch({ changes: { from: at, to: at + 1, insert: this.checked ? " " : "x" } });
    });
    return box;
  }

  override ignoreEvent() {
    return true;
  }
}

const bullet = Decoration.replace({ widget: new Bullet() });

/**
 * Styles Markdown and hides its syntax, except on lines the cursor is on.
 *
 * @param ranges The parts of the document to cover.
 * @param focused Without focus there is no cursor, so no line shows its syntax.
 */
export function decorate(
  state: EditorState,
  ranges: readonly { from: number; to: number }[],
  focused: boolean,
): DecorationSet {
  const { doc } = state;
  const found: Range<Decoration>[] = [];

  /** Whether the cursor or selection is on any line from `from` to `to`. */
  const active = (from: number, to: number) => {
    if (!focused) return false;
    const [start, end] = [doc.lineAt(from).from, doc.lineAt(to).to];
    return state.selection.ranges.some((range) => range.from <= end && range.to >= start);
  };
  const hide = (from: number, to: number) => {
    // A plugin may not hide line breaks.
    if (from < to && doc.lineAt(from).to >= to && !active(from, to))
      found.push(hidden.range(from, to));
  };
  /** Hides a mark and the spaces after it. */
  const hideWithSpace = (from: number, to: number) => {
    const line = doc.lineAt(to);
    hide(from, to + (/^[ \t]*/.exec(line.text.slice(to - line.from))?.[0].length ?? 0));
  };
  const eachLine = (from: number, to: number, decoration: Decoration) => {
    for (let at = from; at <= to; ) {
      const line = doc.lineAt(at);
      found.push(decoration.range(line.from));
      at = line.to + 1;
    }
  };

  const blocks = shownBlocks(state);
  /** Whether a widget is there instead. */
  const replaced = (at: number) => {
    let found = false;
    blocks.between(at, at, (from, to) => {
      found ||= from <= at && to > at;
    });
    return found;
  };
  const frontmatter = frontmatterEnd(state);
  if (frontmatter && ranges.some(({ from }) => from <= frontmatter)) {
    eachLine(0, frontmatter, frontmatterLine);
  }

  for (const { from, to } of ranges) {
    syntaxTree(state).iterate({
      from,
      to,
      enter({ node }) {
        if (frontmatter && node.from < frontmatter && node.name !== "Document") {
          return node.to > frontmatter;
        }
        if (replaced(node.from) && node.name !== "Document") return false;
        const span = spans[node.name];
        const heading = headings[node.name];
        if (heading) {
          eachLine(node.from, node.to, heading);
        } else if (span) {
          const url = node.name === "Link" ? node.getChild("URL") : null;
          // `[text]` alone is not a link, and the URL inside one is hidden anyway.
          const plain =
            node.name === "Link" ? !url : /^(Link|Image)$/.test(node.parent?.name ?? "");
          if (!plain && node.from < node.to) found.push(span.range(node.from, node.to));
          if (url && !plain) {
            const [open, close] = node.getChildren("LinkMark");
            if (open && close) {
              hide(open.from, open.to);
              hide(close.from, node.to);
            }
          }
        }

        switch (node.name) {
          case "HeaderMark":
            hideWithSpace(node.from, node.to);
            break;
          case "EmphasisMark":
          case "StrikethroughMark":
            hide(node.from, node.to);
            break;
          case "CodeMark":
            hide(node.from, node.to);
            break;
          case "LinkMark":
            if (node.parent?.name === "Autolink") hide(node.from, node.to);
            break;
          case "WikiLink": {
            const [open, bar, close] = node.getChildren("WikiLinkMark");
            // Without `|text`, the second mark is the last one.
            if (open && bar) hide(open.from, close ? bar.to : open.to);
            if (bar) hide((close ?? bar).from, node.to);
            break;
          }
          case "InlineMath": {
            const [open, close] = node.getChildren("MathMark");
            const oneLine = doc.lineAt(node.from).to >= node.to;
            if (!open || !close || !oneLine || active(node.from, node.to)) break;
            const widget = new MathWidget(doc.sliceString(open.to, close.from), false);
            found.push(Decoration.replace({ widget }).range(node.from, node.to));
            return false;
          }
          case "WikiEmbed":
          case "Image": {
            const read = (from: number, to: number) => doc.sliceString(from, to);
            const widget = embedWidget(node, read, false, embedsVersion(state))?.(false);
            const oneLine = doc.lineAt(node.from).to >= node.to;
            // Inside text, only an image.
            if (!widget || !IMAGE.test(widget.link.target)) break;
            if (!oneLine || active(node.from, node.to)) break;
            found.push(Decoration.replace({ widget }).range(node.from, node.to));
            return false;
          }
          case "BlockMath":
            eachLine(node.from, node.to, mathLine);
            break;
          case "Table":
            eachLine(node.from, node.to, tableLine);
            break;
          case "HorizontalRule":
            if (active(node.from, node.to)) break;
            eachLine(node.from, node.to, ruleLine);
            hide(node.from, node.to);
            break;
          case "QuoteMark":
            hideWithSpace(node.from, node.to);
            break;
          case "Blockquote": {
            // One inside another looks like the outer one.
            if (node.parent?.name === "Blockquote") break;
            const first = doc.lineAt(node.from);
            const title = /^(\s*>\s*)(\[!([\w-]+)\][+-]?[ \t]*)(.*)$/.exec(first.text);
            const [, before = "", mark = "", name = "", rest = ""] = title ?? [];
            if (!title || first.from + before.length < node.from) {
              eachLine(node.from, node.to, quoteLine);
              break;
            }
            const look = CALLOUTS[name.toLowerCase()] ?? "note";
            eachLine(
              node.from,
              node.to,
              Decoration.line({ class: `cm-callout cm-callout-${look}` }),
            );
            found.push(Decoration.line({ class: "cm-callout-title" }).range(first.from));
            found.push(
              Decoration.line({ class: "cm-callout-end" }).range(doc.lineAt(node.to).from),
            );
            if (active(first.from, first.to)) break;
            const at = first.from + before.length;
            if (rest.trim()) hide(at, at + mark.length);
            else {
              const widget = new CalloutName(name);
              found.push(Decoration.replace({ widget }).range(at, at + mark.length));
            }
            break;
          }
          case "FencedCode":
            eachLine(node.from, node.to, codeLine);
            found.push(codeStart.range(doc.lineAt(node.from).from));
            found.push(codeEnd.range(doc.lineAt(node.to).from));
            break;
          case "ListMark": {
            const item = node.parent;
            if (item?.parent?.name !== "BulletList" || active(node.from, node.to)) break;
            const task = item.getChild("Task")?.getChild("TaskMarker");
            if (!task) {
              found.push(bullet.range(node.from, node.to));
            } else if (doc.lineAt(node.from).to >= task.to) {
              const checked = /x/i.test(doc.sliceString(task.from, task.to));
              const widget = new Checkbox(checked, !state.readOnly);
              found.push(Decoration.replace({ widget }).range(node.from, task.to));
            }
            break;
          }
        }
      },
    });
  }
  return Decoration.set(found, true);
}

export const livePreview = ViewPlugin.fromClass(
  class {
    decorations: DecorationSet;

    constructor(view: EditorView) {
      this.decorations = decorate(view.state, view.visibleRanges, view.hasFocus);
    }

    update(update: ViewUpdate) {
      if (
        update.docChanged ||
        update.viewportChanged ||
        update.selectionSet ||
        update.focusChanged ||
        syntaxTree(update.startState) !== syntaxTree(update.state) ||
        shownBlocks(update.startState) !== shownBlocks(update.state)
      ) {
        const { state, visibleRanges, hasFocus } = update.view;
        this.decorations = decorate(state, visibleRanges, hasFocus);
      }
    }
  },
  { decorations: (plugin) => plugin.decorations },
);
