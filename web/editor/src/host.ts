import { Facet } from "@codemirror/state";
import type { EditorView } from "@codemirror/view";
import type { Link } from "./links";

/** What an embed shows. */
export type Embed =
  | { kind: "note"; path: string; title: string; text: string }
  | { kind: "image"; url: string }
  /** Something that can't be shown. */
  | { kind: "file" };

/** What an editor needs from the app. `from` is the note that a link is in: the one being edited, if `null`. */
export interface Host {
  follow(link: Link, from: string | null): void;
  /** `null` if there is nothing there. */
  embed(link: Link, from: string | null): Promise<Embed | null>;
  /** How to draw code blocks in `language` as something else, if there is a way. */
  codeBlock(language: string): DrawCode | null;
  /** Called with what has been drawn in place of some of a note. */
  drawn(element: HTMLElement, kind: DrawnKind, from: string | null): void;
  /** Draws TeX. */
  math(source: string, display: boolean): Promise<HTMLElement>;
}

/** Draws a code block that holds `source`. May return what to call when it is no longer shown. */
export type DrawCode = (
  source: string,
  element: HTMLElement,
  from: string | null,
) => (() => void) | undefined;

export type DrawnKind = "table" | "math" | "embed" | "code";

export interface Context {
  host: Host;
  from: string | null;
  /** How many embeds this is inside. */
  depth: number;
  /** Shows a note inside another. */
  nest(parent: HTMLElement, text: string, from: string): EditorView;
}

export const context = Facet.define<Context, Context | null>({
  combine: ([first]) => first ?? null,
});

/** How many embeds can be inside each other. */
export const MAX_DEPTH = 3;
