import type { ActorInfo, FileChange, TurnInfo } from "@nomoji/ipc";
import { parent, title } from "../../workspace/paths";

export function actorName(actor: ActorInfo): string {
  if (actor.kind === "human") return "You";
  if (actor.kind === "external") return "Another program";
  return isPlugin(actor) ? `The plugin ${actor.id.slice(PLUGIN.length)}` : actor.id;
}

const PLUGIN = "plugin:";

export function isPlugin({ kind, id }: ActorInfo): boolean {
  return kind === "agent" && id.startsWith(PLUGIN);
}

function verb({ kind, path, from }: FileChange): string {
  if (kind === "renamed") return parent(path) === parent(from ?? "") ? "Renamed" : "Moved";
  return { created: "Created", modified: "Edited", deleted: "Deleted" }[kind];
}

/** What happened to one file. */
export function describeChange(change: FileChange): string {
  const from = change.from == null ? "" : `${title(change.from)} to `;
  const folder = verb(change) === "Moved" ? `${parent(change.path) || "the vault"}` : null;
  if (folder !== null) return `Moved ${title(change.path)} to ${folder}`;
  return `${verb(change)} ${from}${title(change.path)}`;
}

/** What a turn did to the vault. */
export function describeTurn({ files, changes, reverts, status }: TurnInfo): string {
  const [first] = changes;
  let done = "Changed nothing";
  if (files === 0 && status === "active") done = "Working";
  if (first && files === 1) done = describeChange(first);
  else if (first) {
    const verbs = new Set(changes.map(verb));
    // `changes` may not hold them all.
    const same = verbs.size === 1 && changes.length === files;
    done = `${same ? verb(first) : "Changed"} ${files} files`;
  }
  return reverts === null ? done : `Undid a turn: ${done.charAt(0).toLowerCase()}${done.slice(1)}`;
}

/** When something happened, as short as it can be. */
export function formatTime(iso: string, now = new Date(), locale?: string): string {
  const time = new Date(iso);
  if (Number.isNaN(time.getTime())) return iso;
  const clock = time.toLocaleTimeString(locale, { hour: "numeric", minute: "2-digit" });
  if (time.toDateString() === now.toDateString()) return clock;
  const year = time.getFullYear() === now.getFullYear() ? undefined : "numeric";
  const day = time.toLocaleDateString(locale, { month: "short", day: "numeric", year });
  return `${day}, ${clock}`;
}

export interface DiffLine {
  kind: "same" | "added" | "removed" | "gap";
  text: string;
}

/** The lines of a unified diff. */
export function parseDiff(diff: string): DiffLine[] {
  const lines: DiffLine[] = [];
  for (const line of diff.split("\n").slice(0, -1)) {
    const text = line.slice(1).replace(/\r$/, "");
    if (line.startsWith("@@")) {
      if (lines.length) lines.push({ kind: "gap", text: "" });
    } else if (line.startsWith("+")) lines.push({ kind: "added", text });
    else if (line.startsWith("-")) lines.push({ kind: "removed", text });
    // A line that starts with a backslash says that there is no newline at the end.
    else if (!line.startsWith("\\")) lines.push({ kind: "same", text });
  }
  return lines;
}

export interface Memo {
  body: string;
  openQuestions: string[];
  next: string | null;
}

/** The parts of a memo: see `docs/spec/turns.md`. */
export function parseMemo(memo: string): Memo {
  const [, header, body] = /^---\r?\n([\s\S]*?)\r?\n---\r?\n([\s\S]*)$/.exec(memo) ?? [
    "",
    "",
    memo,
  ];
  const field = (name: string): unknown => {
    const value = new RegExp(`^${name}: (.*)$`, "m").exec(header ?? "")?.[1];
    try {
      return value === undefined ? null : JSON.parse(value);
    } catch {
      // Someone has edited it. It is still there to read in the file.
      return null;
    }
  };
  const questions = field("open_questions");
  const next = field("next");
  const reason = typeof next === "object" && next !== null && "reason" in next ? next.reason : null;
  return {
    body: (body ?? "").trim(),
    openQuestions: Array.isArray(questions) ? questions.filter((q) => typeof q === "string") : [],
    next: typeof reason === "string" ? reason : null,
  };
}
