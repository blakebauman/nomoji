import { markdown, markdownLanguage } from "@codemirror/lang-markdown";
import { Text } from "@codemirror/state";
import { frontmatterEnd } from "./live-preview";
import { syntax } from "./syntax";

export interface Heading {
  /** From 1, the biggest, to 6. */
  level: number;
  text: string;
  /** Counted from 0. */
  line: number;
}

const { parser } = markdown({ base: markdownLanguage, extensions: syntax }).language;

/** What is written around a heading's words: `**`, `[[`, and so on. */
const HIDDEN = new Set([
  "HeaderMark",
  "EmphasisMark",
  "StrikethroughMark",
  "CodeMark",
  "LinkMark",
  "WikiLinkMark",
  "URL",
  "LinkTitle",
]);

/** The headings of a note, in order. Those without words are left out. */
export function outline(doc: string): Heading[] {
  const lines = Text.of(doc.split(/\r\n?|\n/));
  const text = lines.toString();
  const start = frontmatterEnd({ doc: lines });
  const headings: Heading[] = [];
  parser.parse(text).iterate({
    enter(node) {
      const level = /^(?:ATX|Setext)Heading(\d)$/.exec(node.name)?.[1];
      if (!level) return;
      if (node.to <= start) return false;
      let words = "";
      let at = node.from;
      node.node.cursor().iterate((inner) => {
        // A link written with a bar shows only what is after it.
        const target =
          inner.name === "WikiLinkTarget" && inner.node.nextSibling?.to !== inner.node.parent?.to;
        if (!HIDDEN.has(inner.name) && !target) return;
        words += text.slice(at, Math.max(at, inner.from));
        at = Math.max(at, inner.to);
        return false;
      });
      words = (words + text.slice(at, node.to)).replace(/\s+/g, " ").trim();
      if (words)
        headings.push({
          level: Number(level),
          text: words,
          line: lines.lineAt(node.from).number - 1,
        });
      return false;
    },
  });
  return headings;
}
