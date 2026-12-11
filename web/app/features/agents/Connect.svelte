<script lang="ts">
  import type { AgentInfo, ConnectionInfo } from "@nomoji/ipc";
  import type { Workspace } from "../../workspace/workspace.svelte";
  import { shell } from "./agent";

  /** How to connect another program as an agent. */
  const { workspace, agent }: { workspace: Workspace; agent: AgentInfo } = $props();
  let connection = $state.raw<ConnectionInfo | null>(null);
  let copied = $state("");

  const { id } = $derived(agent.settings);
  const windows = navigator.platform.startsWith("Win");
  const ways = $derived(
    connection && [
      {
        name: "Claude Code",
        text: `claude mcp add nomoji -- ${shell([connection.command, ...connection.args], windows)}`,
      },
      {
        name: "Claude Desktop, in claude_desktop_config.json",
        text: JSON.stringify(
          { mcpServers: { nomoji: { command: connection.command, args: connection.args } } },
          null,
          2,
        ),
      },
      {
        name: "Anything else, over HTTP",
        text: `${connection.url}\nAuthorization: Bearer ${connection.token}`,
      },
    ],
  );

  async function connect() {
    connection = (await workspace.connectAgent(id)) ?? null;
  }

  async function disconnect() {
    await workspace.disconnectAgent(id);
    connection = null;
  }

  async function copy(text: string) {
    await navigator.clipboard.writeText(text);
    copied = text;
  }
</script>

<section aria-label="Connecting">
  {#if !ways}
    <p>
      {agent.connected
        ? "A program can connect as this agent while the vault is open."
        : "Connect a program that can use MCP, such as Claude Code, to let it work as this agent."}
    </p>
  {:else}
    <p>Whoever has these can use the vault as this agent, so keep them to yourself.</p>
    {#each ways as { name, text } (name)}
      <div class="way">
        <h3>{name}</h3>
        <button class="button" aria-label="Copy for {name}" onclick={() => copy(text)}>{copied === text ? "Copied" : "Copy"}</button>
        <pre>{text}</pre>
      </div>
    {/each}
  {/if}
  <div class="actions">
    {#if !ways}
      <button class="button main" onclick={connect}>{agent.connected ? "Show how to connect" : "Connect a program"}</button>
    {/if}
    {#if agent.connected}
      <button class="button" onclick={disconnect}>Disconnect</button>
    {/if}
  </div>
</section>

<style>
  section {
    display: grid;
    gap: 12px;
  }

  p {
    margin: 0;
    color: var(--muted);
  }

  .way {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    gap: 4px 8px;
    align-items: center;
  }

  h3 {
    margin: 0;
    font-size: 13px;
  }

  pre {
    grid-column: 1 / -1;
    margin: 0;
    padding: 8px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-box);
    background: var(--panel);
    font-family: var(--mono);
    font-size: 12px;
    overflow-x: auto;
    user-select: text;
  }

  .actions {
    display: flex;
    gap: 8px;
  }
</style>
