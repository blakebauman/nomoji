<script lang="ts">
  import type { Workspace } from "../../workspace/workspace.svelte";
  import GraphCanvas from "./GraphCanvas.svelte";
  import { around } from "./model";

  /** What is linked to the active note. */
  const { workspace }: { workspace: Workspace } = $props();
  const { graph } = $derived(workspace);
  const places = new Map<string, readonly [number, number]>();

  $effect(() => {
    void workspace.indexVersion;
    void workspace.historyVersion;
    graph.refresh();
  });

  const path = $derived(workspace.activePath);
  const shown = $derived(
    graph.info && path !== null ? around(graph.info, path, graph.depth) : null,
  );

  async function open(path: string) {
    await workspace.openNote(path);
    await workspace.focusEditor();
  }
</script>

{#if graph.error}
  <p>Couldn't read the graph: {graph.error}</p>
{:else if path === null}
  <p>Open a note to see what is around it.</p>
{:else if shown}
  <label>
    Links away
    <select bind:value={graph.depth}>
      {#each [1, 2, 3] as depth (depth)}
        <option value={depth}>{depth}</option>
      {/each}
    </select>
  </label>
  {#if shown.nodes.length}
    <GraphCanvas
      {shown}
      touched={graph.recent}
      active={path}
      {places}
      theme={workspace.settings.values.theme}
      onopen={open}
    />
  {/if}
{/if}

<style>
  p {
    margin: 0;
    padding: 4px 8px;
    color: var(--muted);
  }

  label {
    display: flex;
    flex: none;
    align-items: center;
    gap: 8px;
    padding: 4px 8px;
  }

  select {
    padding: 3px 10px;
    border: 1px solid var(--edge);
    border-radius: var(--radius-control);
    background-color: var(--field);
    color: var(--ink);
    font: inherit;
  }

  select {
    padding-right: 30px;
  }
</style>
