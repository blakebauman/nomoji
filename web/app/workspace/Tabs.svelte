<script lang="ts">
  import X from "@lucide/svelte/icons/x";
  import { tick } from "svelte";
  import { title } from "./paths";
  import type { Pane, Workspace } from "./workspace.svelte";

  const { workspace, pane }: { workspace: Workspace; pane: Pane } = $props();
  let list = $state<HTMLElement>();

  async function keydown(event: KeyboardEvent, path: string) {
    workspace.pane = pane;
    if (event.key === "ArrowRight") workspace.cycleTabs(1);
    else if (event.key === "ArrowLeft") workspace.cycleTabs(-1);
    else if (event.key === "Delete") await workspace.closeTab(path, pane);
    else return;
    event.preventDefault();
    await tick();
    list?.querySelector<HTMLElement>('[aria-selected="true"]')?.focus();
  }

  function middleClick(event: MouseEvent, path: string) {
    if (event.button !== 1) return;
    event.preventDefault();
    workspace.closeTab(path, pane);
  }
</script>

{#if pane.tabs.length}
  <div class="tabs" role="tablist" aria-label="Open notes" bind:this={list}>
    {#each pane.tabs as tab (tab)}
      {@const selected = tab === pane.active && pane.view === null}
      <div class="tab" class:selected role="presentation"
        draggable="true"
        ondragstart={(event) => {
          workspace.dragged = { buffer: tab, pane };
          event.dataTransfer?.setData("text/plain", tab.path);
        }}
        ondragend={() => (workspace.dragged = null)}
      >
        <button
          class="name"
          role="tab"
          aria-selected={selected}
          aria-controls="note-{pane.id}-{tab.id}"
          tabindex={tab === pane.active ? 0 : -1}
          title={tab.conflict !== null || tab.error !== null ? `${tab.path} (not saved)` : tab.path}
          onclick={() => {
            workspace.pane = pane;
            workspace.activePath = tab.path;
            workspace.focusEditor();
          }}
          onauxclick={(event) => middleClick(event, tab.path)}
          onkeydown={(event) => keydown(event, tab.path)}>{#if tab.conflict !== null || tab.error !== null}<span class="unsaved" aria-hidden="true"></span>{/if}{title(tab.path)}</button
        >
        <button
          class="icon-button"
          tabindex="-1"
          aria-label="Close {title(tab.path)}"
          onclick={() => workspace.closeTab(tab.path, pane)}
        >
          <X size={12} />
        </button>
      </div>
    {/each}
  </div>
{/if}

<style>
  .tabs {
    display: flex;
    flex: 1;
    min-width: 0;
    height: 100%;
    overflow-x: auto;
    scrollbar-width: none;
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
    box-shadow: inset 0 2px 0 var(--accent);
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

  .unsaved {
    display: inline-block;
    width: 7px;
    height: 7px;
    margin-right: 6px;
    border-radius: 50%;
    background: var(--danger);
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
