<script lang="ts">
  import AgentView from "../features/agents/AgentView.svelte";
  import SettingsView from "../features/settings/SettingsView.svelte";
  import TurnView from "../features/turn-timeline/TurnView.svelte";
  import { describe } from "./commands.svelte";
  import Editor from "./Editor.svelte";
  import Tabs from "./Tabs.svelte";
  import type { Pane, Workspace } from "./workspace.svelte";

  const { workspace, pane, corner }: {
    workspace: Workspace;
    pane: Pane;
    /** Whether it is in the top right corner. */
    corner: boolean;
  } = $props();
  const several = $derived(workspace.panes.length > 1);
  const inUse = $derived(several && workspace.pane === pane);
  let over = $state(false);

  const droppable = $derived(workspace.dragged !== null && workspace.dragged.pane !== pane);

  function drop(event: DragEvent) {
    const { dragged } = workspace;
    over = false;
    if (!dragged || !droppable) return;
    event.preventDefault();
    workspace.dragged = null;
    workspace.moveTab(dragged.buffer, dragged.pane, pane);
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="pane"
  class:in-use={inUse}
  class:over={over && droppable}
  onpointerdown={() => (workspace.pane = pane)}
  onfocusin={() => (workspace.pane = pane)}
  ondragover={(event) => {
    if (!droppable) return;
    event.preventDefault();
    over = true;
  }}
  ondragleave={() => (over = false)}
  ondrop={drop}
>
  <header>
    <Tabs {workspace} {pane} />
    <span class="space"></span>
    <button
      class="icon-button"
      aria-label="Split right"
      title="Split right ({describe("Mod+\\")})"
      onclick={() => {
        workspace.pane = pane;
        workspace.split(false);
      }}
    >
      <svg viewBox="0 0 16 16" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.3" aria-hidden="true">
        <path d="M1.5 2.5h13v11h-13zM8 2.5v11" />
      </svg>
    </button>
    {#if several}
      <button class="icon-button" aria-label="Close pane" title="Close pane" onclick={() => workspace.closePane(pane)}>
        <svg viewBox="0 0 16 16" width="12" height="12" aria-hidden="true">
          <path d="M3 3l10 10M13 3L3 13" stroke="currentColor" stroke-width="1.5" />
        </svg>
      </button>
    {/if}
    {#if corner}
      <button
        class="icon-button"
        aria-label="About this note"
        aria-pressed={workspace.details !== null}
        title="Backlinks ({describe("Mod+Shift+B")}) and history ({describe("Mod+Shift+H")})"
        onclick={() => (workspace.details = workspace.details === null ? "backlinks" : null)}
      >
        <svg viewBox="0 0 16 16" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.3" aria-hidden="true">
          <path d="M1.5 2.5h13v11h-13zM10 2.5v11" />
        </svg>
      </button>
    {/if}
  </header>
  {#each pane.tabs as buffer (buffer)}
    <Editor {workspace} {pane} {buffer} />
  {/each}
  {#if pane.view}
    {#key pane.view}
      {#if "turn" in pane.view}
        <TurnView {workspace} id={pane.view.turn} />
      {:else if "agent" in pane.view}
        <AgentView {workspace} id={pane.view.agent} />
      {:else}
        <SettingsView {workspace} />
      {/if}
    {/key}
  {:else if !pane.tabs.length}
    <p class="empty">
      Open a note from the list, or press {describe("Mod+P")} to find one or {describe("Mod+N")} to create one.
    </p>
  {/if}
</div>

<style>
  .pane {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-width: 0;
    min-height: 0;
  }

  header {
    display: flex;
    flex: none;
    align-items: center;
    gap: 2px;
    height: 38px;
    padding-right: 6px;
    border-bottom: 1px solid var(--line);
    background: var(--panel);
  }

  .in-use header {
    box-shadow: inset 0 -1px 0 var(--accent);
  }

  .over {
    box-shadow: inset 0 0 0 2px var(--accent);
  }

  header .icon-button {
    flex: none;
  }

  .space {
    flex: 0 1000 auto;
    margin-left: auto;
  }

  [aria-pressed="true"] {
    background: var(--selected);
    color: var(--ink);
  }

  .empty {
    margin: auto;
    padding: 24px;
    color: var(--muted);
    text-align: center;
  }
</style>
