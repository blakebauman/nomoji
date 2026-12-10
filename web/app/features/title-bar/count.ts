/** Languages such as Chinese have no spaces between words, so this doesn't only split at those. */
const segmenter = new Intl.Segmenter(undefined, { granularity: "word" });

export interface Count {
  words: number;
  characters: number;
  paragraphs: number;
}

/** What a note has, apart from the properties at its top. */
export function count(text: string): Count {
  const body = text.replace(/^---\r?\n[\s\S]*?\r?\n---(\r?\n|$)/, "");
  let words = 0;
  for (const { isWordLike } of segmenter.segment(body)) if (isWordLike) words++;
  let characters = 0;
  for (const character of body) if (!/\s/.test(character)) characters++;
  const paragraphs = body.split(/\n\s*\n/).filter((block) => block.trim()).length;
  return { words, characters, paragraphs };
}
