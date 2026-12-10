import type { InlineContext, MarkdownConfig } from "@lezer/markdown";

const BANG = 33;
const HASH = 35;
const OPEN = 91;
const CLOSE = 93;
const BAR = 124;

/** `[[target]]`, `[[target|text]]` or `![[target]]`, starting at `pos`. */
function wikiLink(cx: InlineContext, next: number, pos: number): number {
  const open = next === BANG ? pos + 1 : pos;
  if (cx.char(open) !== OPEN || cx.char(open + 1) !== OPEN) return -1;
  const from = open + 2;
  let bar = -1;
  for (let at = from; at < cx.end; at++) {
    const char = cx.char(at);
    if (char === OPEN || char === 10) return -1;
    if (char === BAR && bar < 0) bar = at;
    if (char !== CLOSE) continue;
    if (cx.char(at + 1) !== CLOSE || at === from) return -1;
    const mark = (start: number, end: number) => cx.elt("WikiLinkMark", start, end);
    const target = cx.elt("WikiLinkTarget", from, bar < 0 ? at : bar);
    const text = bar < 0 ? [] : [mark(bar, bar + 1)];
    return cx.addElement(
      cx.elt(next === BANG ? "WikiEmbed" : "WikiLink", pos, at + 2, [
        mark(pos, from),
        target,
        ...text,
        mark(at, at + 2),
      ]),
    );
  }
  return -1;
}

/** `#tag` at `pos`: the same rules as the Rust `nomoji-markdown` crate. */
function hashtag(cx: InlineContext, next: number, pos: number): number {
  if (next !== HASH || (pos > cx.offset && !/\s/.test(cx.slice(pos - 1, pos)))) return -1;
  const name = /^[\p{L}\p{N}_/-]+/u.exec(cx.slice(pos + 1, cx.end))?.[0];
  if (!name || !/[^\p{N}/]/u.test(name)) return -1;
  return cx.addElement(cx.elt("Hashtag", pos, pos + 1 + name.length));
}

/** The parts of NOMOJI's Markdown that the standard parser does not know. */
export const syntax: MarkdownConfig = {
  defineNodes: ["WikiLink", "WikiEmbed", "WikiLinkMark", "WikiLinkTarget", "Hashtag"],
  parseInline: [
    { name: "WikiLink", parse: wikiLink, before: "Link" },
    { name: "Hashtag", parse: hashtag, after: "Escape" },
  ],
};
