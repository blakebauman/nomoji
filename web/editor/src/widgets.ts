import { type EditorView, WidgetType } from "@codemirror/view";
import { context, type DrawCode, type DrawnKind, type Embed } from "./host";
import type { Link } from "./links";

/** Puts the cursor in what a widget stands for, so that its source shows. */
export function editAt(view: EditorView, pos: number) {
  view.dispatch({ selection: { anchor: pos } });
  view.focus();
}

/** Lets the app add to what a widget shows. */
export function drawn(element: HTMLElement, kind: DrawnKind, view: EditorView) {
  const found = view.state.facet(context);
  found?.host.drawn(element, kind, found.from);
}

/** Makes clicking a widget show its source, unless it was a click on something inside. */
function editOnClick(element: HTMLElement, view: EditorView) {
  element.addEventListener("mousedown", (event) => {
    if (event.button !== 0 || event.defaultPrevented || view.state.readOnly) return;
    event.preventDefault();
    editAt(view, view.posAtDOM(element));
  });
}

/** Makes a link of an element in a widget. */
export function linkElement(link: Link, view: EditorView): HTMLElement {
  const element = document.createElement("span");
  element.className = "cm-link";
  const found = view.state.facet(context);
  element.addEventListener("mousedown", (event) => {
    if (event.button === 0) event.preventDefault();
  });
  element.addEventListener("click", () => found?.host.follow(link, found.from));
  return element;
}

/** Shows TeX in `element`: the source, until it has been drawn. */
export function drawMath(element: HTMLElement, source: string, display: boolean, view: EditorView) {
  element.textContent = source;
  view.state
    .facet(context)
    ?.host.math(source, display)
    .then((made) => {
      element.replaceChildren(made);
      drawn(element, "math", view);
      view.requestMeasure();
    })
    .catch(() => {});
}

export class MathWidget extends WidgetType {
  constructor(
    readonly source: string,
    readonly display: boolean,
    /** Whether an agent wrote it and nobody has reviewed that. */
    readonly marked = false,
  ) {
    super();
  }

  override eq(other: MathWidget) {
    return (
      other.source === this.source && other.display === this.display && other.marked === this.marked
    );
  }

  override toDOM(view: EditorView) {
    const element = document.createElement(this.display ? "div" : "span");
    element.className = this.display ? "cm-block cm-math" : "cm-math-inline";
    element.classList.toggle("cm-agent", this.marked);
    drawMath(element, this.source, this.display, view);
    editOnClick(element, view);
    return element;
  }
}

const endings = new WeakMap<HTMLElement, () => void>();

/** What a block is in. */
export interface Inside {
  /** The space before it, in a list. */
  indent: string;
  /** The classes of a quote's or callout's lines. */
  class: string;
}

const NOTHING: Inside = { indent: "", class: "" };

/** A code block that the app draws. */
export class CodeWidget extends WidgetType {
  constructor(
    readonly source: string,
    readonly draw: DrawCode,
    readonly marked = false,
    readonly inside: Inside = NOTHING,
  ) {
    super();
  }

  override eq(other: CodeWidget) {
    return (
      other.source === this.source &&
      other.draw === this.draw &&
      other.marked === this.marked &&
      other.inside.indent === this.inside.indent &&
      other.inside.class === this.inside.class
    );
  }

  override toDOM(view: EditorView) {
    const element = document.createElement("div");
    element.className = `cm-block cm-drawn-code ${this.inside.class}`.trimEnd();
    let place = element;
    if (this.inside.indent) {
      element.classList.add("cm-indented");
      const indent = document.createElement("span");
      indent.textContent = this.inside.indent;
      place = document.createElement("div");
      element.append(indent, place);
    }
    element.classList.toggle("cm-agent", this.marked);
    const end = this.draw(this.source, place, view.state.facet(context)?.from ?? null);
    // It may be drawn only later, or drawn again.
    const resized = new ResizeObserver(() => view.requestMeasure());
    resized.observe(element);
    endings.set(element, () => {
      resized.disconnect();
      end?.();
    });
    drawn(place, "code", view);
    editOnClick(element, view);
    return element;
  }

  override destroy(element: HTMLElement) {
    endings.get(element)?.();
    endings.delete(element);
  }
}

/** What an embed's element shows. */
interface Shown {
  /** Tells whether something else should be shown now. */
  key: string;
  nested: EditorView | null;
}

const shown = new WeakMap<HTMLElement, Shown>();

export class EmbedWidget extends WidgetType {
  constructor(
    readonly link: Link,
    /** Whether it has a line of its own. */
    readonly block: boolean,
    /** How wide an image should be, in pixels. */
    readonly width: number | null,
    /** Goes up when what it shows may have changed. */
    readonly version: number,
    readonly marked = false,
  ) {
    super();
  }

  override eq(other: EmbedWidget) {
    return (
      other.link.target === this.link.target &&
      other.link.wiki === this.link.wiki &&
      other.block === this.block &&
      other.width === this.width &&
      other.version === this.version &&
      other.marked === this.marked
    );
  }

  override toDOM(view: EditorView) {
    const element = document.createElement(this.block ? "div" : "span");
    shown.set(element, { key: "", nested: null });
    editOnClick(element, view);
    this.updateDOM(element, view);
    return element;
  }

  override updateDOM(element: HTMLElement, view: EditorView) {
    if ((element.tagName === "DIV") !== this.block || !shown.has(element)) return false;
    element.className = this.block ? "cm-block cm-embed" : "cm-embed-inline";
    element.classList.toggle("cm-agent", this.marked);
    if (!element.hasChildNodes()) element.textContent = this.link.target;
    const found = view.state.facet(context);
    if (!found) return true;
    const key = JSON.stringify([this.link, this.width]);
    element.dataset.wants = key;
    found.host
      .embed(this.link, found.from)
      .then((embed) => {
        // It may have been taken away, or be wanted for something else by now.
        if (shown.has(element) && element.dataset.wants === key) this.#show(element, embed, view);
      })
      .catch(() => {});
    return true;
  }

  #show(element: HTMLElement, embed: Embed | null, view: EditorView) {
    const key = JSON.stringify([this.link, this.width, embed]);
    const before = shown.get(element);
    if (before?.key === key) return;
    before?.nested?.destroy();
    const now: Shown = { key, nested: null };
    shown.set(element, now);
    if (embed?.kind === "image") {
      const image = document.createElement("img");
      image.src = embed.url;
      image.alt = this.link.target;
      if (this.width !== null) image.width = this.width;
      image.addEventListener("load", () => view.requestMeasure());
      element.replaceChildren(image);
    } else if (embed?.kind === "note") {
      const title = linkElement(this.link, view);
      title.classList.add("cm-embed-title");
      title.textContent = embed.title;
      const body = document.createElement("div");
      element.replaceChildren(title, body);
      now.nested = view.state.facet(context)?.nest(body, embed.text, embed.path) ?? null;
    } else {
      const link = linkElement(this.link, view);
      link.textContent = embed ? this.link.target : `${this.link.target} (not found)`;
      element.replaceChildren(link);
    }
    drawn(element, "embed", view);
    view.requestMeasure();
  }

  override destroy(element: HTMLElement) {
    shown.get(element)?.nested?.destroy();
    shown.delete(element);
  }
}
