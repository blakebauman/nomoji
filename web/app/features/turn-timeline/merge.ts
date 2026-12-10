import type { MergeChunk } from "@nomoji/ipc";

/** What to do with lines that a turn and a later edit both changed. */
export type ChunkChoice = { kind: "now" } | { kind: "before" } | { kind: "own"; text: string };

/** The merged text, or `null` until every conflict has a choice. */
export function mergedText(
  chunks: readonly MergeChunk[],
  choices: readonly (ChunkChoice | undefined)[],
): string | null {
  let text = "";
  for (const [index, chunk] of chunks.entries()) {
    if (chunk.kind === "merged") {
      text += chunk.text;
      continue;
    }
    const choice = choices[index];
    if (!choice) return null;
    if (choice.kind === "now") text += chunk.now;
    else if (choice.kind === "before") text += chunk.before;
    else text += likeLines(choice.text, chunk.now || chunk.before);
  }
  return text;
}

/** Gives text from a text box the line endings of `model`. */
function likeLines(text: string, model: string): string {
  if (text === "") return "";
  const ending = model.includes("\r\n") ? "\r\n" : "\n";
  const lines = text.replace(/\n$/, "").split("\n").join(ending);
  return model.endsWith("\n") ? lines + ending : lines;
}

/** The last or first lines of some text, to show where a conflict is. */
export function nearby(text: string, end: "first" | "last", count = 2): string {
  const lines = text.replace(/\r?\n$/, "").split(/\r?\n/);
  return (end === "first" ? lines.slice(0, count) : lines.slice(-count)).join("\n");
}
