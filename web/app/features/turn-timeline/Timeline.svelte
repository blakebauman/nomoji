<script lang="ts">
  import { commands, type TurnInfo } from "@nomoji/ipc";
  import type { Workspace } from "../../workspace/workspace.svelte";
  import TurnItem from "./TurnItem.svelte";

  /** The history of one file, or of the vault if `path` is `null`. */
  const { workspace, path }: { workspace: Workspace; path: string | null } = $props();
  let found = $state.raw<{ path: string | null; turns: TurnInfo[]; more: boolean } | null>(null);
  let error = $state<string | null>(null);

  $effect(() => {
    workspace.historyVersion;
    const wanted = path;
    let current = true;
    commands.turns(wanted, null).then((result) => {
      if (!current) return;
      error = result.status === "error" ? result.error.message : null;
      if (result.status === "ok") found = { path: wanted, ...result.data };
    });
    return () => {
      current = false;
    };
  });

  async function showMore() {
    const before = found;
    const last = before?.turns.at(-1);
    if (!before || !last) return;
    const result = await commands.turns(before.path, last.id);
    // It was loaded again meanwhile.
    if (found !== before) return;
    if (result.status === "error") error = result.error.message;
    else found = { ...before, ...result.data, turns: [...before.turns, ...result.data.turns] };
  }
</script>

{#if error}
  <p role="status">Couldn't read the history: {error}</p>
{:else if found && found.path === path}
  {#if found.turns.length}
    <ul>
      {#each found.turns as turn (turn.id)}
        <li><TurnItem {workspace} {turn} /></li>
      {/each}
    </ul>
    {#if found.more}
      <button class="button" onclick={showMore}>Show older</button>
    {/if}
  {:else}
    <p>{path === null ? "Nothing has changed since you first opened this vault." : "Nothing has changed this note since you first opened this vault."}</p>
  {/if}
{/if}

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

  .button {
    margin: 8px;
  }
</style>
