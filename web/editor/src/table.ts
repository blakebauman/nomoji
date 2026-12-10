import { markdown, markdownLanguage } from "@codemirror/lang-markdown";
import { type EditorView, WidgetType } from "@codemirror/view";
import type { SyntaxNode } from "@lezer/common";
import { linkOf } from "./links";
import { syntax } from "./syntax";
import { drawMath, drawn, editAt, linkElement } from "./widgets";

const { parser } = markdown({ base: markdownLanguage, extensions: syntax }).language;

const ELEMENTS: Record<string, string> = {
  Emphasis: "em",
  StrongEmphasis: "strong",
  Strikethrough: "del",
  InlineCode: "code",
};

/** Adds the formatted text from `from` to `to`, which `node` covers, to `parent`. */
function addInline(
  parent: Element,
  node: SyntaxNode,
  from: number,
  to: number,
  source: string,
  view: EditorView,
) {
  let at = from;
  const text = (end: number) => {
    // Tables need bars escaped, even in code.
    if (end > at) parent.append(source.slice(at, end).replaceAll("\\|", "|"));
  };
  for (let child = node.firstChild; child && child.from < to; child = child.nextSibling) {
    if (child.from < at) continue;
    text(child.from);
    addNode(parent, child, source, view);
    at = child.to;
  }
  text(to);
}

function addNode(parent: Element, node: SyntaxNode, source: string, view: EditorView) {
  const read = (from: number, to: number) => source.slice(from, to);
  const { name, from, to } = node;
  const tag = ELEMENTS[name];
  if (tag) {
    const element = document.createElement(tag);
    if (tag === "code") element.className = "cm-code";
    addInline(element, node, from, to, source, view);
    parent.append(element);
  } else if (name === "WikiLink" || name === "WikiEmbed") {
    const link = linkOf(node, read);
    const [open, bar, close] = node.getChildren("WikiLinkMark");
    if (!link || !open || !bar) return;
    const element = linkElement(link, view);
    // Without `|text`, the second mark is the last one.
    element.textContent = close ? read(bar.to, close.from) : link.target;
    parent.append(element);
  } else if (name === "Link" || name === "Image") {
    const [open, close] = node.getChildren("LinkMark");
    if (!open || !close || !node.getChild("URL")) {
      parent.append(read(from, to));
      return;
    }
    const link = linkOf(node, read);
    const element = link ? linkElement(link, view) : document.createElement("span");
    element.classList.add("cm-link");
    addInline(element, node, open.to, close.from, source, view);
    parent.append(element);
  } else if (name === "InlineMath") {
    const [open, close] = node.getChildren("MathMark");
    const element = document.createElement("span");
    if (open && close) drawMath(element, read(open.to, close.from), false, view);
    parent.append(element);
  } else if (name === "Hashtag") {
    const element = document.createElement("span");
    element.className = "cm-tag";
    element.textContent = read(from, to);
    parent.append(element);
  } else if (name === "Escape") {
    parent.append(read(from + 1, to));
  } else if (!name.endsWith("Mark")) {
    addInline(parent, node, from, to, source, view);
  }
}

/** The cells of a row, by column. */
function cells(row: SyntaxNode): SyntaxNode[] {
  const found: SyntaxNode[] = [];
  let column = 0;
  for (let child = row.firstChild; child; child = child.nextSibling) {
    if (child.name === "TableCell") found[column] = child;
    // The one that the row starts with is not between two cells.
    else if (child.from > row.from) column++;
  }
  return found;
}

/** How each column is aligned, from the row of dashes. */
function alignments(dashes: string): string[] {
  const columns = dashes
    .trim()
    .replace(/^\||\|$/g, "")
    .split("|");
  return columns.map((column) => {
    const [left, right] = [column.trim().startsWith(":"), column.trim().endsWith(":")];
    return right ? (left ? "center" : "right") : "";
  });
}

export class TableWidget extends WidgetType {
  constructor(
    readonly source: string,
    /** Whether an agent wrote some of it and nobody has reviewed that. */
    readonly marked = false,
  ) {
    super();
  }

  override eq(other: TableWidget) {
    return other.source === this.source && other.marked === this.marked;
  }

  override toDOM(view: EditorView) {
    const element = document.createElement("div");
    element.className = "cm-block cm-table";
    element.classList.toggle("cm-agent", this.marked);
    const table = document.createElement("table");
    element.append(table);
    const node = parser.parse(this.source).topNode.getChild("Table");
    const dashes = node?.getChild("TableDelimiter");
    const aligned = alignments(dashes ? this.source.slice(dashes.from, dashes.to) : "");
    for (let row = node?.firstChild; row; row = row.nextSibling) {
      if (row.name !== "TableHeader" && row.name !== "TableRow") continue;
      const line = document.createElement("tr");
      const found = cells(row);
      for (const [column, align] of aligned.entries()) {
        const cell = document.createElement(row.name === "TableHeader" ? "th" : "td");
        const inside = found[column];
        cell.style.textAlign = align;
        cell.dataset.at = String(inside?.from ?? row.to);
        if (inside) addInline(cell, inside, inside.from, inside.to, this.source, view);
        line.append(cell);
      }
      table.append(line);
    }
    element.addEventListener("mousedown", (event) => {
      if (event.button !== 0 || event.defaultPrevented || view.state.readOnly) return;
      event.preventDefault();
      const cell = event.target instanceof Element ? event.target.closest("[data-at]") : null;
      const at = cell instanceof HTMLElement ? Number(cell.dataset.at) : 0;
      editAt(view, view.posAtDOM(element) + at);
    });
    drawn(element, "table", view);
    return element;
  }
}
