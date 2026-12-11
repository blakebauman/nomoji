/** Vault paths: relative, separated by `/`. The vault itself is `""`. */

export function parent(path: string): string {
  return path.slice(0, Math.max(0, path.lastIndexOf("/")));
}

export function basename(path: string): string {
  return path.slice(path.lastIndexOf("/") + 1);
}

export function join(folder: string, name: string): string {
  return folder ? `${folder}/${name}` : name;
}

/** Whether `path` is `folder` or inside it. */
export function within(folder: string, path: string): boolean {
  return folder === "" || path === folder || path.startsWith(`${folder}/`);
}

/** Where `path` ends up when `from`, at or above it, moves to `to`. */
export function rebase(path: string, from: string, to: string): string {
  return within(from, path) ? to + path.slice(from.length) : path;
}

/** The name people see. Notes hide their extension. */
export function title(path: string): string {
  return basename(path).replace(/\.md$/i, "");
}

/** The part of a name that `title` hides. */
export function hiddenExtension(path: string): string {
  return basename(path).slice(title(path).length);
}

/** A path in `folder` that nothing uses, ignoring case as many disks do. */
export function unusedPath(
  taken: Iterable<string>,
  folder: string,
  name: string,
  ext = "",
): string {
  const lower = new Set(Array.from(taken, (path) => path.toLowerCase()));
  for (let count = 1; ; count++) {
    const path = join(folder, `${name}${count > 1 ? ` ${count}` : ""}${ext}`);
    if (!lower.has(path.toLowerCase())) return path;
  }
}

/** Follows any `.` and `..` in a path. One that leaves the vault keeps its `..`. */
export function normalize(path: string): string {
  const parts: string[] = [];
  for (const part of path.split("/")) {
    if (part === "..") {
      if (parts.length && parts.at(-1) !== "..") parts.pop();
      else parts.push(part);
    } else if (part && part !== ".") parts.push(part);
  }
  return parts.join("/");
}

/**
 * For each path, what tells it apart from others of the same title: the first folder above it that
 * differs, or "". `root` is what to call the vault itself.
 */
export function distinguish(paths: readonly string[], root = ""): string[] {
  const above = (path: string) => parent(path).split("/").reverse();
  return paths.map((path) => {
    const alike = paths.filter((other) => other !== path && title(other) === title(path));
    if (!alike.length) return "";
    if (parent(path) === "") return root;
    const folders = above(path);
    const same = (count: number) => (other: string) =>
      above(other).slice(0, count).join("/") === folders.slice(0, count).join("/");
    for (let count = 1; count <= folders.length; count++) {
      if (!alike.some(same(count))) return `${folders[count - 1]}${count > 1 ? "/…" : ""}`;
    }
    return parent(path);
  });
}

const LONG_NAME = 18;

/** A long name, and the date or number at the end of it, which can be what matters. */
export function splitName(name: string): [string, string] {
  // Letters that join, as in Arabic, can't be split.
  const simple = /^[\p{Script=Latin}\p{Number}\p{Punctuation}\p{Separator}]*$/u.test(name);
  if (!simple || name.length <= LONG_NAME) return [name, ""];
  const end = /[\s_-]+(?:\d{4}-\d{2}-\d{2}|[\d.]{1,8})$/.exec(name)?.[0] ?? "";
  return [name.slice(0, name.length - end.length), end];
}
