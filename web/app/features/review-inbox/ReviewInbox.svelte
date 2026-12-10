<script lang="ts">
  import type { Workspace } from "../../workspace/workspace.svelte";
  import TurnItem from "../turn-timeline/TurnItem.svelte";

  const { workspace }: { workspace: Workspace } = $props();
</script>

{#if workspace.unreviewed.length}
  <ul>
    {#each workspace.unreviewed as turn (turn.id)}
      <li><TurnItem {workspace} {turn} /></li>
    {/each}
  </ul>
{:else}
  <p>Nothing to review. What agents do shows up here.</p>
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
</style>
