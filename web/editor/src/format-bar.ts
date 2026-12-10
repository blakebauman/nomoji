import { type EditorState, type Extension, StateEffect, StateField } from "@codemirror/state";
import {
  type EditorView,
  keymap,
  showTooltip,
  type Tooltip,
  type TooltipView,
  ViewPlugin,
} from "@codemirror/view";
import { canFormat, type Format, format, hasFormat } from "./format";

const isMac = typeof navigator !== "undefined" && navigator.platform.startsWith("Mac");

interface Button {
  format: Format;
  name: string;
  key?: string;
  /** SVG paths, from Lucide. */
  icon: string[];
}

const BUTTONS: Button[] = [
  {
    format: "bold",
    name: "Bold",
    key: isMac ? "⌘B" : "Ctrl+B",
    icon: ["M6 12h9a4 4 0 0 1 0 8H7a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1h7a4 4 0 0 1 0 8"],
  },
  {
    format: "italic",
    name: "Italic",
    key: isMac ? "⌘I" : "Ctrl+I",
    icon: ["M19 4h-9", "M14 20H5", "M15 4 9 20"],
  },
  {
    format: "strike",
    name: "Strikethrough",
    key: isMac ? "⇧⌘X" : "Ctrl+Shift+X",
    icon: ["M16 4H9a3 3 0 0 0-2.83 4", "M14 12a4 4 0 0 1 0 8H6", "M4 12h16"],
  },
  { format: "code", name: "Code", icon: ["m16 18 6-6-6-6", "m8 6-6 6 6 6"] },
  {
    format: "math",
    name: "Math",
    icon: [
      "M18 7V5a1 1 0 0 0-1-1H6.5a.5.5 0 0 0-.4.8l4.5 6a2 2 0 0 1 0 2.4l-4.5 6a.5.5 0 0 0 .4.8H17a1 1 0 0 0 1-1v-2",
    ],
  },
  {
    format: "link",
    name: "Link",
    key: isMac ? "⌘K" : "Ctrl+K",
    icon: [
      "M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71",
      "M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71",
    ],
  },
  {
    format: "clear",
    name: "Clear formatting",
    icon: ["M4 7V4h16v3", "M5 20h6", "M13 4 8 20", "m15 15 5 5", "m20 15-5 5"],
  },
];

function draw(paths: string[]): SVGElement {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  for (const [name, value] of Object.entries({
    width: "16",
    height: "16",
    viewBox: "0 0 24 24",
    fill: "none",
    stroke: "currentColor",
    "stroke-width": "2",
    "stroke-linecap": "round",
    "stroke-linejoin": "round",
    "aria-hidden": "true",
  })) {
    svg.setAttribute(name, value);
  }
  for (const d of paths) {
    const path = document.createElementNS("http://www.w3.org/2000/svg", "path");
    path.setAttribute("d", d);
    svg.append(path);
  }
  return svg;
}

function bar(view: EditorView): TooltipView {
  const dom = document.createElement("div");
  dom.className = "cm-format";
  dom.setAttribute("role", "toolbar");
  dom.setAttribute("aria-label", "Format");
  const buttons = BUTTONS.map(({ format: kind, name, key, icon }, at) => {
    const button = document.createElement("button");
    button.type = "button";
    button.tabIndex = at ? -1 : 0;
    button.ariaLabel = name;
    button.title = key ? `${name} (${key})` : name;
    button.append(draw(icon));
    button.addEventListener("click", () => {
      format(view, kind);
      // A link's address is written next.
      if (kind === "link") view.focus();
    });
    dom.append(button);
    return button;
  });
  // The text stays selected.
  dom.addEventListener("mousedown", (event) => event.preventDefault());
  dom.addEventListener("keydown", (event) => {
    const at = buttons.indexOf(document.activeElement as HTMLButtonElement);
    const step = { ArrowRight: 1, ArrowLeft: -1 }[event.key];
    if (event.key === "Escape") view.focus();
    else if (step) {
      const next = buttons[(at + step + buttons.length) % buttons.length];
      for (const button of buttons) button.tabIndex = button === next ? 0 : -1;
      next?.focus();
    } else return;
    event.preventDefault();
    event.stopPropagation();
  });
  const show = (state: EditorState) => {
    for (const [at, { format: kind }] of BUTTONS.entries()) {
      if (kind !== "clear") buttons[at]?.setAttribute("aria-pressed", `${hasFormat(state, kind)}`);
    }
  };
  show(view.state);
  return {
    dom,
    offset: { x: 0, y: 6 },
    update({ state, docChanged, selectionSet }) {
      if (docChanged || selectionSet) show(state);
    },
  };
}

/** Whether the bar is out of the way: while text is being selected, or after Escape. */
const setHidden = StateEffect.define<boolean>();

interface Value {
  hidden: boolean;
  tooltip: Tooltip | null;
}

const field = StateField.define<Value>({
  create: () => ({ hidden: false, tooltip: null }),
  update(value, transaction) {
    let { hidden } = value;
    if (transaction.selection && !transaction.isUserEvent("select.pointer")) hidden = false;
    for (const effect of transaction.effects) if (effect.is(setHidden)) hidden = effect.value;
    if (hidden === value.hidden && !transaction.docChanged && !transaction.selection) return value;
    const { state } = transaction;
    const { from, empty } = state.selection.main;
    if (hidden || empty || !canFormat(state)) return { hidden, tooltip: null };
    return { hidden, tooltip: { pos: from, above: true, create: bar } };
  },
  provide: (from) => showTooltip.from(from, ({ tooltip }) => tooltip),
});

/** Waits until the mouse is let go of, which may be outside the editor. */
const selecting = ViewPlugin.fromClass(
  class {
    readonly end: () => void;
    down = false;

    constructor(readonly view: EditorView) {
      this.end = () => {
        if (!this.down) return;
        this.down = false;
        view.dispatch({ effects: setHidden.of(false) });
      };
      window.addEventListener("mouseup", this.end);
    }

    destroy() {
      window.removeEventListener("mouseup", this.end);
    }
  },
  {
    eventHandlers: {
      mousedown(_, view) {
        this.down = true;
        view.dispatch({ effects: setHidden.of(true) });
      },
    },
  },
);

/** A bar of formats over what is selected. */
export const formatBar: Extension = [
  field,
  selecting,
  keymap.of([
    {
      key: "Alt-F10",
      run(view) {
        const button = view.dom.querySelector<HTMLElement>('.cm-format [tabindex="0"]');
        button?.focus();
        return button !== null;
      },
    },
    {
      key: "Escape",
      run(view) {
        if (!view.state.field(field).tooltip) return false;
        view.dispatch({ effects: setHidden.of(true) });
        return true;
      },
    },
  ]),
];
