import type { AgentSettings, ApprovalWants, RunStep } from "@nomoji/ipc";
import { title } from "../../workspace/paths";

/** What a new agent starts as. It can read everything and change nothing. */
export const NEW_AGENT: AgentSettings = {
  id: "",
  name: "",
  read: ["**"],
  write: [],
  approve: { turns: false, deletes: true, moves: true, overwrites: true },
  limits: { files: 20, bytes: 500_000, minutes: 30, tokens: 500_000 },
  pluginTools: false,
  model: { provider: { kind: "anthropic" }, name: "claude-opus-5-5", instructions: "" },
};

/** An id for an agent that is called `name`. */
export function idFor(name: string, taken: string[]): string {
  const ascii = name.normalize("NFKD").replace(/\p{M}/gu, "").toLowerCase();
  const id =
    ascii
      .replace(/[^a-z0-9]+/g, "-")
      .replace(/^-|-$/g, "")
      .slice(0, 40) || "agent";
  let free = id;
  for (let number = 2; taken.includes(free); number++) free = `${id}-${number}`;
  return free;
}

/** The lines of a text box that has something on each. */
export function linesOf(text: string): string[] {
  return text
    .split("\n")
    .map((line) => line.trim())
    .filter(Boolean);
}

const TOOLS: Record<string, string> = {
  search: "Searched for",
  read_note: "Read",
  list_notes: "Listed the notes",
  get_backlinks: "Looked for links to",
  get_outgoing_links: "Looked at the links in",
  get_tags: "Looked at the tags",
  read_turn_log: "Read the history",
  read_memo: "Read a memo",
  request_turn: "Asked for a turn",
  check_request: "Checked on a request",
  complete_turn: "Finished its turn",
  abandon_turn: "Gave up its turn",
  create_note: "Created",
  edit_note: "Edited",
  rename_note: "Renamed",
  move_note: "Moved",
  delete_note: "Deleted",
  add_link: "Added a link to",
  set_frontmatter: "Changed the properties of",
};

/** What an agent did with a tool. */
export function describeStep(step: Extract<RunStep, { kind: "tool" }>): string {
  const what = TOOLS[step.name] ?? step.name;
  if (!step.about) return what;
  return `${what} ${step.name === "search" ? `“${step.about}”` : title(step.about)}`;
}

/** What an agent waits for the user to allow. */
export function describeWants(wants: ApprovalWants): string {
  if (wants.kind === "turn") return `Wants to work in ${wants.scope.join(", ")}`;
  const { kind, path, from } = wants.change;
  const verb = { created: "create", modified: "edit", deleted: "delete" };
  if (kind === "renamed") return `Wants to move ${from} to ${path}`;
  return `Wants to ${verb[kind]} ${title(path)}`;
}

/** Quotes arguments for a shell. */
export function shell(args: string[], windows: boolean): string {
  const quote = (arg: string) => {
    if (/^[\w@%+=:,./-]+$/.test(arg)) return arg;
    return windows ? `"${arg}"` : `'${arg.replaceAll("'", "'\\''")}'`;
  };
  return args.map(quote).join(" ");
}
