/**
 * The separator that reproduces `doc` exactly. With mixed line endings this is `\n`, which leaves
 * each `\r` in the text.
 */
export function lineSeparator(doc: string): "\n" | "\r\n" {
  const onlyCrlf = doc.includes("\r\n") && !/[^\r]\n|^\n|\r(?!\n)/.test(doc);
  return onlyCrlf ? "\r\n" : "\n";
}

/** The smallest single replacement that turns `before` into `after`. */
export function changeBetween(before: string, after: string) {
  const shorter = Math.min(before.length, after.length);
  let start = 0;
  while (start < shorter && before[start] === after[start]) start++;
  let end = 0;
  while (end < shorter - start && before.at(-1 - end) === after.at(-1 - end)) end++;
  return { from: start, to: before.length - end, insert: after.slice(start, after.length - end) };
}
