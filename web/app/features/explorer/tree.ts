import type { EntryInfo } from "@nomoji/ipc";
import { basename, parent, title } from "../../workspace/paths";

export interface Row extends EntryInfo {
  /** 1 at the top of the vault. */
  level: number;
}

export type Children = Map<string, EntryInfo[]>;

const byName = new Intl.Collator(undefined, { numeric: true, sensitivity: "base" });

/** The entries in each folder: folders first, then by name, with "2" before "10". */
export function groupByFolder(entries: EntryInfo[]): Children {
  const children: Children = new Map();
  for (const entry of entries) {
    const folder = parent(entry.path);
    const siblings = children.get(folder);
    if (siblings) siblings.push(entry);
    else children.set(folder, [entry]);
  }
  for (const siblings of children.values()) {
    siblings.sort(
      (a, b) =>
        Number(b.folder) - Number(a.folder) || byName.compare(basename(a.path), basename(b.path)),
    );
  }
  return children;
}

/** Every row on show, top to bottom. */
export function visibleRows(children: Children, isExpanded: (path: string) => boolean): Row[] {
  const rows: Row[] = [];
  const add = (folder: string, level: number) => {
    for (const entry of children.get(folder) ?? []) {
      rows.push({ ...entry, level });
      if (entry.folder && isExpanded(entry.path)) add(entry.path, level + 1);
    }
  };
  add("", 1);
  return rows;
}

/** The next row after `index` whose name starts with `letter`, wrapping around. */
export function typeAhead(rows: Row[], index: number, letter: string): Row | undefined {
  const following = [...rows.slice(index + 1), ...rows.slice(0, index + 1)];
  return following.find((row) =>
    title(row.path).toLocaleLowerCase().startsWith(letter.toLocaleLowerCase()),
  );
}
