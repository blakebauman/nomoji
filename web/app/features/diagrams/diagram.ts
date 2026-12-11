import type { DrawCode } from "@nomoji/editor";
import type { MermaidConfig } from "mermaid";
import { readColor } from "../../workspace/colors";
import { FIT, type Zoom, zoomable } from "./zoom";

/** How many diagrams to remember, so that ones that come back into view don't make the page jump. */
const REMEMBERED = 50;

/** What has been drawn, by its source and colors. The last used is last. */
const remembered = new Map<string, string>();
/** How diagrams were zoomed, by their source. */
const zooms = new Map<string, Zoom>();
/** What draws again the diagrams that show, when colors change. */
const showing = new Set<() => void>();
/** Mermaid has one configuration for everything, so diagrams are drawn one at a time. */
let queue: Promise<unknown> = Promise.resolve();
let watching = false;
/** Those of the theme, once they have been read. */
let current: Colors | null = null;
let count = 0;

/** Draws a Mermaid diagram. */
export const drawDiagram: DrawCode = (source, element) => {
  watchColors();
  const place = document.createElement("div");
  place.className = "cm-diagram";
  // Keeps the styles in a diagram, which may be an agent's, from the rest of the app.
  const zooming = zoomable(place, zooms.get(source) ?? FIT, (zoom) => {
    if (zoom.scale === 1) zooms.delete(source);
    else remember(zooms, source, zoom);
  });
  const problem = document.createElement("pre");
  problem.className = "cm-diagram-problem";
  // Until it has been drawn.
  problem.textContent = source;
  element.replaceChildren(problem);

  let stopped = false;
  let wanted = "";
  const show = (svg: string) => {
    if (place.parentElement !== element) element.replaceChildren(place);
    zooming.show(pictureOf(svg));
  };
  const draw = () => {
    current ??= themeColors();
    const colors = current;
    const key = JSON.stringify([source, colors]);
    if (key === wanted) return;
    wanted = key;
    const known = remembered.get(key);
    if (known !== undefined) {
      remember(remembered, key, known);
      show(known);
      return;
    }
    const isWanted = () => !stopped && wanted === key;
    queue = queue.then(async () => {
      if (!isWanted()) return;
      try {
        const svg = await render(source, colors);
        remember(remembered, key, svg);
        if (isWanted()) show(svg);
      } catch (error) {
        if (!isWanted()) return;
        problem.setAttribute("role", "alert");
        problem.textContent = `Couldn't draw this diagram.\n\n${messageOf(error)}`;
        element.replaceChildren(problem);
      }
    });
  };
  draw();
  showing.add(draw);
  return () => {
    stopped = true;
    showing.delete(draw);
    zooming.stop();
  };
};

async function render(source: string, colors: Colors): Promise<string> {
  const { default: mermaid } = await import("mermaid");
  mermaid.initialize(configOf(colors));
  const { svg } = await mermaid.render(`diagram-${count++}`, source);
  return svg;
}

function remember<Value>(all: Map<string, Value>, key: string, value: Value) {
  all.delete(key);
  all.set(key, value);
  for (const oldest of all.keys()) {
    if (all.size <= REMEMBERED) break;
    all.delete(oldest);
  }
}

/** What to show of what Mermaid drew. */
function pictureOf(svg: string): HTMLElement {
  const picture = document.createElement("div");
  // Text in the editor wraps and is spaced in ways that Mermaid didn't measure.
  picture.style.cssText = "all: initial; display: block";
  picture.innerHTML = svg;
  const drawn = picture.querySelector("svg");
  if (drawn) {
    drawn.style.display = "block";
    drawn.style.margin = "0 auto";
    // Some have a width of their own, which may not fit.
    const most = drawn.style.maxWidth;
    drawn.style.maxWidth = most ? `min(100%, ${most})` : "100%";
    drawn.style.height = "auto";
  }
  // A link would take the window away from the app.
  for (const link of picture.querySelectorAll("a")) {
    for (const name of ["href", "xlink:href", "target"]) link.removeAttribute(name);
  }
  return picture;
}

function messageOf(error: unknown): string {
  if (error instanceof Error) return error.message;
  // What Mermaid throws for bad source isn't always an `Error`.
  if (typeof error === "object" && error && "message" in error) return String(error.message);
  return String(error);
}

const NAMES = [
  "--bg",
  "--panel",
  "--hover",
  "--selected",
  "--ink",
  "--muted",
  "--edge",
  "--danger",
  "--accent",
  "--code-string",
  "--code-number",
  "--code-name",
  "--code-keyword",
  "--agent-mark",
] as const;

/** The theme's colors, in a form that Mermaid can read. */
type Colors = Record<(typeof NAMES)[number], string>;

function themeColors(): Colors {
  const hex = (name: string) =>
    `#${readColor(document.body, name)
      .map((part) =>
        Math.round(part * 255)
          .toString(16)
          .padStart(2, "0"),
      )
      .join("")}`;
  return Object.fromEntries(NAMES.map((name) => [name, hex(name)])) as Colors;
}

function configOf(colors: Colors): MermaidConfig {
  const font = getComputedStyle(document.body).fontFamily;
  const many: Record<string, string> = {};
  const series = [
    colors["--accent"],
    colors["--code-string"],
    colors["--code-number"],
    colors["--code-name"],
    colors["--code-keyword"],
    colors["--agent-mark"],
  ];
  for (let i = 0; i < 12; i++) {
    const color = series[i % series.length] ?? colors["--accent"];
    many[`pie${i + 1}`] = color;
    many[`cScale${i}`] = color;
    many[`cScaleLabel${i}`] = colors["--bg"];
    // Mermaid has eight of these, and mindmaps use the first.
    if (i < 8) {
      many[`git${i}`] = color;
      many[`gitBranchLabel${i}`] = colors["--bg"];
    }
  }
  // Mermaid's other default, ELK, can stop the window for seconds.
  const dagre = { layout: "dagre" } as const;
  return {
    startOnLoad: false,
    securityLevel: "strict",
    suppressErrorRendering: true,
    // What a diagram can't set for itself. Its own CSS could reach the rest of the app.
    secure: [
      "secure",
      "securityLevel",
      "startOnLoad",
      "maxTextSize",
      "maxEdges",
      "suppressErrorRendering",
      "dompurifyConfig",
      "themeCSS",
      "fontFamily",
      "altFontFamily",
    ],
    look: "classic",
    flowchart: dagre,
    class: dagre,
    state: dagre,
    er: dagre,
    requirement: dagre,
    usecase: dagre,
    agentflow: dagre,
    fontFamily: font,
    theme: "base",
    themeVariables: {
      darkMode: brightness(colors["--bg"]) < brightness(colors["--ink"]),
      fontFamily: font,
      background: colors["--bg"],
      textColor: colors["--ink"],
      titleColor: colors["--ink"],
      lineColor: colors["--muted"],
      primaryColor: colors["--panel"],
      primaryTextColor: colors["--ink"],
      primaryBorderColor: colors["--edge"],
      mainBkg: colors["--panel"],
      nodeBorder: colors["--edge"],
      secondaryColor: colors["--hover"],
      secondaryTextColor: colors["--ink"],
      secondaryBorderColor: colors["--edge"],
      tertiaryColor: colors["--selected"],
      tertiaryTextColor: colors["--ink"],
      tertiaryBorderColor: colors["--edge"],
      clusterBkg: colors["--bg"],
      clusterBorder: colors["--edge"],
      edgeLabelBackground: colors["--bg"],
      noteBkgColor: colors["--hover"],
      noteTextColor: colors["--ink"],
      noteBorderColor: colors["--edge"],
      errorBkgColor: colors["--panel"],
      errorTextColor: colors["--danger"],
      pieOpacity: "1",
      pieStrokeColor: colors["--bg"],
      pieOuterStrokeColor: colors["--bg"],
      pieSectionTextColor: colors["--bg"],
      ...many,
    },
  };
}

function brightness(hex: string): number {
  const value = Number.parseInt(hex.slice(1), 16);
  return 0.3 * (value >> 16) + 0.59 * ((value >> 8) & 255) + 0.11 * (value & 255);
}

/** Draws diagrams again when the theme or a snippet changes, or the computer goes light or dark. */
function watchColors() {
  if (watching) return;
  watching = true;
  const redraw = () => {
    current = null;
    for (const draw of showing) draw();
  };
  matchMedia("(prefers-color-scheme: dark)").addEventListener("change", redraw);
  new MutationObserver(redraw).observe(document.documentElement, {
    attributeFilter: ["data-theme", "style"],
  });
  // Where the app puts snippets.
  new MutationObserver(redraw).observe(document.head, { childList: true });
}
