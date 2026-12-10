import {
  type AgentInfo,
  type ApprovalInfo,
  commands,
  type IpcError,
  type RunInfo,
} from "@nomoji/ipc";

/** The agents of the open vault, and what they are doing. */
export class Agents {
  list = $state.raw<AgentInfo[]>([]);
  /** What the user has yet to decide, oldest first. */
  approvals = $state.raw<ApprovalInfo[]>([]);
  /** Oldest first. */
  runs = $state.raw<RunInfo[]>([]);
  error = $state<string | null>(null);
  /** Goes up when a vault is opened or closed. */
  #vault = 0;
  #refreshing: Promise<void> | null = null;
  #again = false;

  /** Reads everything again. Calling this often is fine. */
  refresh(): Promise<void> {
    if (this.#refreshing) {
      this.#again = true;
    } else {
      this.#refreshing = this.#read().finally(() => {
        this.#refreshing = null;
      });
    }
    return this.#refreshing;
  }

  clear() {
    this.#vault++;
    this.list = [];
    this.approvals = [];
    this.runs = [];
    this.error = null;
  }

  async #read() {
    do {
      this.#again = false;
      const vault = this.#vault;
      const [list, approvals, runs] = await Promise.all([
        commands.agents(),
        commands.approvals(),
        commands.agentRuns(),
      ]);
      if (vault !== this.#vault) continue;
      this.error = null;
      const fail = ({ kind, message }: IpcError) => {
        if (kind !== "noVault") this.error = message;
      };
      if (list.status === "ok") this.list = list.data;
      else fail(list.error);
      if (approvals.status === "ok") this.approvals = approvals.data;
      else fail(approvals.error);
      if (runs.status === "ok") this.runs = runs.data;
      else fail(runs.error);
    } while (this.#again);
  }
}
