import type { Text } from "@codemirror/state";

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

export interface Callout {
  /** The class of its lines. */
  class: string;
  name: string;
  /** Where `[!type]` is. */
  from: number;
  to: number;
  title: string;
}

/** The callout that a quote which starts at `from` is, if it is one. */
export function calloutAt(doc: Text, from: number): Callout | null {
  const first = doc.lineAt(from);
  const found = /^(\s*>\s*)(\[!([\w-]+)\][+-]?[ \t]*)(.*)$/.exec(first.text);
  const [, before = "", mark = "", name = "", title = ""] = found ?? [];
  const at = first.from + before.length;
  if (!found || at < from) return null;
  const look = CALLOUTS[name.toLowerCase()] ?? "note";
  return { class: `cm-callout cm-callout-${look}`, name, from: at, to: at + mark.length, title };
}
