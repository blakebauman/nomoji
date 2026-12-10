import type { GraphInfo } from "@nomoji/ipc";
import { title } from "../../workspace/paths";

/** Something in a graph. */
export interface GraphNode {
  /** Identifies it, even when the graph has changed. */
  key: string;
  name: string;
  /** `null` if there is no such note. */
  path: string | null;
  /** How many links it has here. */
  degree: number;
}

/** What to draw. */
export interface Shown {
  nodes: GraphNode[];
  /** Two numbers for each link: the places of what it links in `nodes`. */
  links: Uint32Array;
}

export interface Filters {
  query: string;
  /** Whether to show what links lead to that doesn't exist. */
  missing: boolean;
  /** Whether to show notes that have no links. */
  unlinked: boolean;
}

/** Keeps those that `include` chooses by their number, and the links between them. */
function keep(graph: GraphInfo, include: (number: number) => boolean): Shown {
  const { notes, missing } = graph;
  const places = new Map<number, number>();
  const nodes: GraphNode[] = [];
  for (let number = 0; number < notes.length + missing.length; number++) {
    if (!include(number)) continue;
    places.set(number, nodes.length);
    const path = notes[number]?.path ?? null;
    const name = path === null ? (missing[number - notes.length] ?? "") : title(path);
    nodes.push({ key: path ?? `missing:${name}`, name, path, degree: 0 });
  }
  const links: number[] = [];
  for (const [a, b] of graph.links) {
    const [from, to] = [places.get(a), places.get(b)];
    if (from === undefined || to === undefined) continue;
    links.push(from, to);
    for (const place of [from, to]) {
      const node = nodes[place];
      if (node) node.degree++;
    }
  }
  return { nodes, links: Uint32Array.from(links) };
}

/** Whether a note has every word in its path, and every `tag:name`. */
function matcher(query: string): (path: string, tags: string[]) => boolean {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  return (path, tags) => {
    const text = path.toLowerCase();
    return words.every((word) => {
      if (!word.startsWith("tag:")) return text.includes(word);
      const wanted = word.slice("tag:".length).replace(/^#/, "");
      return tags.some((tag) => {
        const name = tag.toLowerCase();
        return name === wanted || name.startsWith(`${wanted}/`);
      });
    });
  };
}

/** The graph with only what `filters` let through, and if `only` is given, only those paths. */
export function filterGraph(
  graph: GraphInfo,
  { query, missing, unlinked }: Filters,
  only?: ReadonlySet<string>,
): Shown {
  const matches = matcher(query);
  const { notes } = graph;
  const chosen = new Set<number>();
  for (const [number, { path, tags }] of notes.entries()) {
    if (matches(path, tags) && (only?.has(path) ?? true)) chosen.add(number);
  }
  if (missing) {
    // Only what the notes that are shown link to.
    for (const [from, to] of graph.links) {
      if (to >= notes.length && chosen.has(from)) chosen.add(to);
    }
  }
  if (!unlinked) {
    const linked = new Set<number>();
    for (const [from, to] of graph.links) {
      if (chosen.has(from) && chosen.has(to)) linked.add(from).add(to);
    }
    return keep(graph, (number) => linked.has(number));
  }
  return keep(graph, (number) => chosen.has(number));
}

/** The notes that are at most `depth` links from the one at `path`. */
export function around(graph: GraphInfo, path: string, depth: number): Shown {
  const start = graph.notes.findIndex((note) => note.path === path);
  if (start < 0) return { nodes: [], links: new Uint32Array() };
  const neighbors = new Map<number, number[]>();
  const add = (from: number, to: number) => {
    const list = neighbors.get(from);
    if (list) list.push(to);
    else neighbors.set(from, [to]);
  };
  for (const [a, b] of graph.links) {
    add(a, b);
    add(b, a);
  }
  const found = new Set([start]);
  let edge = [start];
  for (let step = 0; step < depth; step++) {
    const next: number[] = [];
    for (const number of edge) {
      for (const other of neighbors.get(number) ?? []) {
        if (found.has(other)) continue;
        found.add(other);
        next.push(other);
      }
    }
    edge = next;
  }
  return keep(graph, (number) => found.has(number));
}

/** Which node the arrow key that points (`dx`, `dy`) leads to. `at` has two numbers for each. */
export function nextNode(at: Float32Array, from: number, dx: number, dy: number): number | null {
  const x = at[from * 2] ?? 0;
  const y = at[from * 2 + 1] ?? 0;
  let best: number | null = null;
  let least = Number.POSITIVE_INFINITY;
  for (let node = 0; node < at.length / 2; node++) {
    if (node === from) continue;
    const right = (at[node * 2] ?? 0) - x;
    const down = (at[node * 2 + 1] ?? 0) - y;
    const along = right * dx + down * dy;
    const aside = Math.abs(right * dy - down * dx);
    // Within 45 degrees of the arrow. Every other node is in one of the four directions.
    if (along <= 0 || aside > along) continue;
    const distance = along + aside * 2;
    if (distance < least) {
      least = distance;
      best = node;
    }
  }
  return best;
}
