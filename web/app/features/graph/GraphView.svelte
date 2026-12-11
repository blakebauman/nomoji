<script lang="ts">
  import X from "@lucide/svelte/icons/x";
  import type { Workspace } from "../../workspace/workspace.svelte";
  import { PERIODS } from "./graph.svelte";
  import GraphCanvas from "./GraphCanvas.svelte";
  import { filterGraph } from "./model";

  const { workspace }: { workspace: Workspace } = $props();
  const { graph } = $derived(workspace);
  let heading: HTMLElement;

  // It takes the place of what the user was doing.
  $effect(() => heading.focus());

  $effect(() => {
    void workspace.indexVersion;
    void workspace.historyVersion;
    graph.refresh();
  });

  const only = $derived(
    graph.onlyTouched && graph.days > 0 ? new Set(graph.recent.keys()) : undefined,
  );
  const shown = $derived(graph.info && filterGraph(graph.info, graph.filters, only));

  function count(amount: number, one: string) {
    return `${amount.toLocaleString()} ${amount === 1 ? one : `${one}s`}`;
  }

  async function open(path: string) {
    await workspace.openNote(path);
    await workspace.focusEditor();
  }

  function keydown(event: KeyboardEvent) {
    if (event.key !== "Escape" || event.defaultPrevented) return;
    event.preventDefault();
    workspace.hideView();
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<section class="view" aria-labelledby="graph-title" onkeydown={keydown}>
  <header>
    <h2 id="graph-title" tabindex="-1" bind:this={heading}>Graph</h2>
    <button class="icon-button" aria-label="Close" title="Close (Esc)" onclick={() => workspace.hideView()}>
      <X size={14} />
    </button>
  </header>
  <div class="filters" role="group" aria-label="What to show">
    <input
      type="search"
      aria-label="Filter notes"
      placeholder="Part of a path, or tag:name"
      spellcheck="false"
      value={graph.filters.query}
      oninput={(event) => (graph.filters = { ...graph.filters, query: event.currentTarget.value })}
      onkeydown={(event) => {
        // The first press only empties it.
        if (event.key !== "Escape" || !graph.filters.query) return;
        event.preventDefault();
        graph.filters = { ...graph.filters, query: "" };
      }}
    />
    <label><input type="checkbox" checked={graph.filters.unlinked} onchange={(event) => (graph.filters = { ...graph.filters, unlinked: event.currentTarget.checked })} /> Notes without links</label>
    <label><input type="checkbox" checked={graph.filters.missing} onchange={(event) => (graph.filters = { ...graph.filters, missing: event.currentTarget.checked })} /> Notes that don't exist yet</label>
    <label>
      <span class="mark" aria-hidden="true"></span> Changed by agents
      <select bind:value={graph.days}>
        {#each PERIODS as { days, name } (days)}
          <option value={days}>{name}</option>
        {/each}
      </select>
    </label>
    <label><input type="checkbox" disabled={graph.days === 0} bind:checked={graph.onlyTouched} /> Only those</label>
    {#if shown}
      <span class="count" role="status">{count(shown.nodes.length, "note")}, {count(shown.links.length / 2, "link")}</span>
    {/if}
  </div>
  {#if graph.error}
    <p>Couldn't read the graph: {graph.error}</p>
  {:else if shown && !shown.nodes.length}
    <p>{graph.info?.notes.length ? "No notes match." : "This vault has no notes yet."}</p>
  {:else if shown}
    <GraphCanvas
      {shown}
      touched={graph.recent}
      active={workspace.activePath}
      places={graph.places}
      theme={workspace.settings.values.theme}
      onopen={open}
    />
  {/if}
</section>

<style>
  .view {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
    background: var(--bg);
  }

  header {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: space-between;
    padding: 10px 16px 0 24px;
  }

  h2 {
    margin: 0;
    font-size: 16px;
    font-weight: 650;
  }

  h2:focus {
    outline: none;
  }

  .filters {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 16px;
    padding: 8px 24px 12px;
    border-bottom: 1px solid var(--line);
  }

  .filters label {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  input[type="search"],
  select {
    padding: 4px 8px;
    border: 1px solid var(--edge);
    border-radius: var(--radius);
    background: var(--bg);
    color: var(--ink);
    font: inherit;
  }

  input[type="search"] {
    flex: 1 1 180px;
    max-width: 280px;
  }

  input::placeholder {
    color: var(--muted);
  }

  input[type="checkbox"] {
    margin: 0;
    accent-color: var(--accent);
  }

  /* As the graph draws them. */
  .mark {
    width: 13px;
    height: 13px;
    border: 1.5px solid var(--agent-mark);
    border-radius: 50%;
    background: radial-gradient(var(--agent-mark) 42%, transparent 46%);
  }

  .count {
    color: var(--muted);
  }

  p {
    margin: 0;
    padding: 24px;
    color: var(--muted);
  }
</style>
