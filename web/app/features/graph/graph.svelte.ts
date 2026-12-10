import { commands, type GraphInfo, type TouchInfo } from "@nomoji/ipc";
import { untrack } from "svelte";
import type { Filters } from "./model";

/** How long to wait for more changes before reading the graph again. */
const PAUSE = 300;

/** For how long an agent's change counts as recent, in days. */
export const PERIODS = [
  { days: 0, name: "Don't show" },
  { days: 1, name: "In the last day" },
  { days: 7, name: "In the last 7 days" },
  { days: 30, name: "In the last 30 days" },
] as const;

/** The links of the open vault. */
export class Graph {
  info = $state.raw<GraphInfo | null>(null);
  error = $state<string | null>(null);
  filters = $state.raw<Filters>({ query: "", missing: false, unlinked: true });
  /** For how many days to show what agents changed. */
  days = $state<number>(7);
  onlyTouched = $state(false);
  /** How many links away to look from the active note. */
  depth = $state(1);
  /** The last change by an agent to each note, by path. */
  touches = $state.raw<ReadonlyMap<string, TouchInfo>>(new Map());
  recent = $derived.by<ReadonlyMap<string, TouchInfo>>(() => {
    const since = Date.now() - this.days * 24 * 60 * 60 * 1000;
    const all = this.days ? [...this.touches] : [];
    return new Map(all.filter(([, { at }]) => Date.parse(at) >= since));
  });
  /** Where each note is in the view of the whole vault, by key. */
  readonly places = new Map<string, readonly [number, number]>();
  #vault = 0;
  #timer: ReturnType<typeof setTimeout> | undefined;

  clear() {
    this.#vault++;
    clearTimeout(this.#timer);
    this.info = null;
    this.error = null;
    this.touches = new Map();
    this.filters = { query: "", missing: false, unlinked: true };
    this.onlyTouched = false;
    this.places.clear();
  }

  /** Reads everything again, at once if nothing is known yet. */
  refresh() {
    clearTimeout(this.#timer);
    this.#timer = setTimeout(() => this.#read(), untrack(() => this.info) ? PAUSE : 0);
  }

  async #read() {
    const vault = this.#vault;
    const [graph, touches] = await Promise.all([commands.graph(), commands.agentTouches()]);
    if (vault !== this.#vault) return;
    const failed = [graph, touches].find((result) => result.status === "error");
    this.error = failed?.status === "error" ? failed.error.message : null;
    if (touches.status === "ok") {
      this.touches = new Map(touches.data.map((touch) => [touch.path, touch]));
    }
    // Most saves change no links, and then nothing should move.
    if (graph.status === "ok" && JSON.stringify(graph.data) !== JSON.stringify(this.info)) {
      this.info = graph.data;
    }
  }
}
