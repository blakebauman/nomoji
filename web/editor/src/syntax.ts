import type { BlockContext, InlineContext, Line, MarkdownConfig } from "@lezer/markdown";

const BANG = 33;
const HASH = 35;
const OPEN = 91;
const CLOSE = 93;
const BAR = 124;
const DOLLAR = 36;
const BACKSLASH = 92;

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

/** `$x$`, or `$$x$$` for math of its own that is not in a block. */
function inlineMath(cx: InlineContext, next: number, pos: number): number {
  if (next !== DOLLAR) return -1;
  const size = cx.char(pos + 1) === DOLLAR ? 2 : 1;
  const from = pos + size;
  // Money has a space before the second dollar sign, or a digit after it.
  if (size === 1 && /\s/.test(cx.slice(from, from + 1))) return -1;
  for (let at = from; at < cx.end; at++) {
    const char = cx.char(at);
    if (char === BACKSLASH) at++;
    if (char !== DOLLAR) continue;
    if (size === 2 && cx.char(at + 1) !== DOLLAR) continue;
    const money =
      size === 1 && (/\s/.test(cx.slice(at - 1, at)) || /\d/.test(cx.slice(at + 1, at + 2)));
    if (at === from || money) return -1;
    return cx.addElement(
      cx.elt("InlineMath", pos, at + size, [
        cx.elt("MathMark", pos, from),
        cx.elt("MathMark", at, at + size),
      ]),
    );
  }
  return -1;
}

/** Math that starts a line with `$$` and ends one with it. */
function blockMath(cx: BlockContext, line: Line): boolean {
  if (cx.depth > 1 || !line.text.startsWith("$$", line.pos)) return false;
  const from = cx.lineStart + line.pos;
  const marks = [cx.elt("MathMark", from, from + 2)];
  let close = line.text.indexOf("$$", line.pos + 2);
  if (close >= 0 && line.text.slice(close + 2).trim()) return false;
  while (close < 0 && cx.nextLine()) {
    const text = line.text.trimEnd();
    if (text.endsWith("$$")) close = text.length - 2;
  }
  // Without an end, it goes on to the end of the note.
  let to = cx.prevLineEnd();
  if (close >= 0) {
    to = cx.lineStart + close + 2;
    marks.push(cx.elt("MathMark", to - 2, to));
    cx.nextLine();
  }
  cx.addElement(cx.elt("BlockMath", from, to, marks));
  return true;
}

/** The parts of NOMOJI's Markdown that the standard parser does not know. */
export const syntax: MarkdownConfig = {
  defineNodes: [
    "WikiLink",
    "WikiEmbed",
    "WikiLinkMark",
    "WikiLinkTarget",
    "Hashtag",
    "InlineMath",
    { name: "BlockMath", block: true },
    "MathMark",
  ],
  parseBlock: [
    {
      name: "BlockMath",
      parse: blockMath,
      endLeaf: (cx, line) => cx.depth === 1 && line.text.startsWith("$$", line.pos),
      before: "SetextHeading",
    },
  ],
  parseInline: [
    { name: "WikiLink", parse: wikiLink, before: "Link" },
    { name: "InlineMath", parse: inlineMath, after: "Escape" },
    { name: "Hashtag", parse: hashtag, after: "Escape" },
  ],
};
