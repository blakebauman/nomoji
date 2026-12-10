<script lang="ts">
  import type { Plugins } from "./plugins.svelte";

  const { plugins }: { plugins: Plugins } = $props();
  const items = $derived(plugins.status.all.filter(({ item }) => item.text !== ""));
</script>

{#if items.length}
  <footer aria-label="Status bar">
    {#each items as { key, plugin, item } (key)}
      {#if item.run}
        <button title={plugins.nameOf(plugin)} onclick={() => item.run?.()}>{item.text}</button>
      {:else}
        <span title={plugins.nameOf(plugin)}>{item.text}</span>
      {/if}
    {/each}
  </footer>
{/if}

<style>
  footer {
    display: flex;
    grid-column: 1 / -1;
    flex-wrap: wrap;
    justify-content: end;
    gap: 0 4px;
    min-width: 0;
    padding: 2px 8px;
    border-top: 1px solid var(--line);
    background: var(--panel);
    color: var(--muted);
    font-size: 12px;
  }

  span,
  button {
    padding: 1px 6px;
    border: 0;
    border-radius: var(--radius);
    background: none;
    color: inherit;
    font: inherit;
    overflow-wrap: anywhere;
  }

  button:hover {
    background: var(--hover);
    color: var(--ink);
  }
</style>
