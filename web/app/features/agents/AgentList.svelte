<script lang="ts">
  import type { AgentInfo } from "@nomoji/ipc";
  import type { Workspace } from "../../workspace/workspace.svelte";

  const { workspace }: { workspace: Workspace } = $props();
  const { agents } = $derived(workspace);
  const viewed = $derived(
    workspace.viewing && "agent" in workspace.viewing ? workspace.viewing.agent : undefined,
  );

  function status({ settings, turn, connected }: AgentInfo): string {
    const { id, model } = settings;
    if (agents.approvals.some(({ actor }) => actor.id === id)) return "Needs you";
    if (turn || agents.runs.some((run) => run.agent === id && run.status === "running")) {
      return "Working";
    }
    if (model) return "";
    return connected ? "Can connect" : "Not connected";
  }
</script>

{#if agents.error}
  <p role="status">Couldn't read the agents: {agents.error}</p>
{/if}
{#if agents.list.length}
  <ul>
    {#each agents.list as agent (agent.settings.id)}
      {@const now = status(agent)}
      <li>
        <button
          class="agent"
          aria-current={viewed === agent.settings.id ? "true" : undefined}
          onclick={() => workspace.showAgent(agent.settings.id)}
        >
          <span class="name">{agent.settings.name}</span>
          {#if now}<span class:strong={now === "Needs you"}>{now}</span>{/if}
        </button>
      </li>
    {/each}
  </ul>
{:else if !agents.error}
  <p>Agents can read and edit notes for you, within the limits you set.</p>
{/if}
<button class="button" onclick={() => workspace.showAgent(null)}>New agent</button>

<style>
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  p {
    margin: 0;
    padding: 4px 8px;
    color: var(--muted);
  }

  .agent {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    gap: 0 8px;
    width: 100%;
    padding: 6px 8px;
    border-radius: var(--radius);
    color: var(--muted);
    text-align: left;
  }

  .agent:hover {
    background: var(--hover);
  }

  .agent[aria-current] {
    background: var(--selected);
  }

  .name {
    color: var(--ink);
    overflow-wrap: anywhere;
  }

  .strong {
    color: var(--accent);
    font-weight: 600;
  }

  .button {
    margin: 8px;
  }
</style>
