<script lang="ts">
  import ChevronRight from "@lucide/svelte/icons/chevron-right";
  import { type Backlinks, commands } from "@nomoji/ipc";
  import type { Workspace } from "../../workspace/workspace.svelte";
  import Mentions from "../mentions/Mentions.svelte";

  const { workspace }: { workspace: Workspace } = $props();
  let found = $state.raw<{ path: string; backlinks: Backlinks } | null>(null);
  let error = $state<string | null>(null);

  $effect(() => {
    workspace.indexVersion;
    const path = workspace.activePath;
    if (path === null) return;
    let current = true;
    commands.backlinks(path).then((result) => {
      if (!current) return;
      error = result.status === "error" ? result.error.message : null;
      if (result.status === "ok") found = { path, backlinks: result.data };
    });
    return () => {
      current = false;
    };
  });

  const backlinks = $derived(found?.path === workspace.activePath ? found?.backlinks : undefined);
</script>

  {#if error}
  <p role="status">Couldn't find backlinks: {error}</p>
{:else if workspace.activePath === null}
  <p>Open a note to see what links to it.</p>
{:else if backlinks}
  {@const { linked, linkedNotes, unlinked } = backlinks}
  <details open>
    <summary><ChevronRight size={14} />Linked mentions <span class="badge">{linkedNotes}</span></summary>
    {#if linkedNotes > linked.length}
      <p>Showing the first {linked.length}.</p>
    {/if}
    {#if linked.length}
      <Mentions {workspace} notes={linked} />
    {:else}
      <p>No notes link here yet.</p>
    {/if}
  </details>
  <details open>
    <summary><ChevronRight size={14} />Unlinked mentions <span class="badge">{unlinked.length}</span></summary>
    {#if unlinked.length}
      <Mentions {workspace} notes={unlinked} />
    {:else}
      <p>No other notes use this note's name.</p>
    {/if}
  </details>
{/if}

<style>
  summary {
    padding: 6px 8px;
    border-radius: var(--radius);
    color: var(--ink);
    display: flex;
    align-items: center;
    gap: 6px;
    font-weight: 500;
    cursor: default;
    list-style: none;
    user-select: none;
  }

  summary::-webkit-details-marker {
    display: none;
  }

  summary > :global(svg) {
    flex: none;
    color: var(--muted);
  }

  details[open] > summary > :global(svg) {
    rotate: 90deg;
  }

  summary:hover {
    background: var(--hover);
  }

  details + details {
    margin-top: 8px;
  }

  p {
    color: var(--muted);
  }

  p {
    margin: 0;
    padding: 4px 8px 8px;
  }
</style>
