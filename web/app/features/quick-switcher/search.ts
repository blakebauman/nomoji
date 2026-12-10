import { title } from "../../workspace/paths";

/** Ignores case, accents and how the disk encodes them. */
function plain(text: string): string {
  return text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
}

/** Whether the letters of `word` are in `text` in order, with anything between. */
function scattered(word: string, text: string): boolean {
  let from = 0;
  for (const letter of word) {
    const index = text.indexOf(letter, from);
    if (index < 0) return false;
    from = index + letter.length;
  }
  return true;
}

/** How poorly `word` matches, or `null` if it does not. */
function rank(word: string, name: string, path: string): number | null {
  const index = name.indexOf(word);
  if (index === 0) return 0;
  if (index > 0) return name.split(/[^\p{L}\p{N}]+/u).some((part) => part.startsWith(word)) ? 1 : 2;
  if (path.includes(word)) return 3;
  if (scattered(word, name)) return 4;
  return scattered(word, path) ? 5 : null;
}

/** The paths that match every word of `query`, best first. Without words, the first `limit`. */
export function search(paths: string[], query: string, limit: number): string[] {
  const words = plain(query).split(/\s+/).filter(Boolean);
  if (!words.length) return paths.slice(0, limit);
  const found: { path: string; rank: number }[] = [];
  for (const path of paths) {
    const [name, whole] = [plain(title(path)), plain(path)];
    let total = 0;
    const matches = words.every((word) => {
      const result = rank(word, name, whole);
      total += result ?? 0;
      return result !== null;
    });
    if (matches) found.push({ path, rank: total });
  }
  found.sort((a, b) => a.rank - b.rank || a.path.length - b.path.length);
  return found.slice(0, limit).map(({ path }) => path);
}
