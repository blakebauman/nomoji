<script lang="ts">
  import { tick } from "svelte";
  import { title } from "./paths";
  import type { Workspace } from "./workspace.svelte";

  const { workspace }: { workspace: Workspace } = $props();
  let list = $state<HTMLElement>();

  async function keydown(event: KeyboardEvent, path: string) {
    if (event.key === "ArrowRight") workspace.cycleTabs(1);
    else if (event.key === "ArrowLeft") workspace.cycleTabs(-1);
    else if (event.key === "Delete") await workspace.closeTab(path);
    else return;
    event.preventDefault();
    await tick();
    list?.querySelector<HTMLElement>('[aria-selected="true"]')?.focus();
  }

  function middleClick(event: MouseEvent, path: string) {
    if (event.button !== 1) return;
    event.preventDefault();
    workspace.closeTab(path);
  }
</script>

{#if workspace.tabs.length}
  <div class="tabs" role="tablist" aria-label="Open notes" bind:this={list}>
    {#each workspace.tabs as tab (tab)}
      {@const selected = tab.path === workspace.activePath}
      <div class="tab" class:selected role="presentation">
        <button
          class="name"
          role="tab"
          aria-selected={selected}
          aria-controls="note-{tab.id}"
          tabindex={selected ? 0 : -1}
          title={tab.path}
          onclick={() => {
            workspace.activePath = tab.path;
            workspace.focusEditor();
          }}
          onauxclick={(event) => middleClick(event, tab.path)}
          onkeydown={(event) => keydown(event, tab.path)}>{title(tab.path)}</button
        >
        <button
          class="icon-button"
          tabindex="-1"
          aria-label="Close {title(tab.path)}"
          onclick={() => workspace.closeTab(tab.path)}
        >
          <svg viewBox="0 0 16 16" width="10" height="10" aria-hidden="true">
            <path d="M3 3l10 10M13 3L3 13" stroke="currentColor" stroke-width="1.5" />
          </svg>
        </button>
      </div>
    {/each}
  </div>
{/if}

<style>
  .tabs {
    display: flex;
    flex: none;
    height: 38px;
    overflow-x: auto;
    scrollbar-width: none;
    background: var(--panel);
    border-bottom: 1px solid var(--line);
  }

  .tab {
    display: flex;
    align-items: center;
    flex: 0 1 190px;
    min-width: 90px;
    padding-right: 6px;
    border-right: 1px solid var(--line);
    color: var(--muted);
  }

  .tab:hover {
    color: var(--ink);
  }

  .selected {
    background: var(--bg);
    color: var(--ink);
  }

  .name {
    flex: 1;
    min-width: 0;
    height: 100%;
    padding: 0 4px 0 12px;
    overflow: hidden;
    text-align: left;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .icon-button {
    flex: none;
    width: 20px;
    height: 20px;
  }

  .tab:not(.selected, :hover, :focus-within) .icon-button {
    opacity: 0;
  }
</style>
