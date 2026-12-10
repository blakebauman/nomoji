import type { Plugin } from "@nomoji/plugin-api";

/** Languages such as Chinese have no spaces between words, so this doesn't only split at those. */
const segmenter = new Intl.Segmenter(undefined, { granularity: "word" });

export function countWords(text: string): number {
  // The properties at the top aren't part of what is written.
  const body = text.replace(/^---\r?\n[\s\S]*?\r?\n---(\r?\n|$)/, "");
  let words = 0;
  for (const { isWordLike } of segmenter.segment(body)) if (isWordLike) words++;
  return words;
}

function describe(words: number): string {
  return `${words.toLocaleString()} ${words === 1 ? "word" : "words"}`;
}

/** How long to wait after a change. Counting a long note takes a while. */
const PAUSE = 200;

let timer: ReturnType<typeof setTimeout> | undefined;

const plugin: Plugin = {
  start(api) {
    const status = api.statusBar.add({ text: "" });
    let shown: string | null = null;
    api.notes.onActive((note) => {
      clearTimeout(timer);
      const count = () => status.set(note ? describe(countWords(note.text)) : "");
      const path = note?.path ?? null;
      // Going to another note doesn't have to wait.
      if (path !== shown) count();
      else timer = setTimeout(count, PAUSE);
      shown = path;
    });

    api.agents.addTool({
      name: "count_words",
      description: "Counts the words in a note.",
      arguments: {
        type: "object",
        properties: { path: { type: "string", description: "The note's path" } },
        required: ["path"],
        additionalProperties: false,
      },
      readOnly: true,
      async run({ path }, call) {
        const note = await call.use("read_note", { path });
        if (typeof note !== "object" || note === null || !("content" in note)) {
          throw new Error("The note couldn't be read.");
        }
        return { words: countWords(String(note.content)) };
      },
    });
  },
  stop() {
    clearTimeout(timer);
  },
};

export default plugin;
