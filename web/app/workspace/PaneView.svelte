<script lang="ts">
  import Columns2 from "@lucide/svelte/icons/columns-2";
  import PanelRight from "@lucide/svelte/icons/panel-right";
  import SquareX from "@lucide/svelte/icons/square-x";
  import AgentView from "../features/agents/AgentView.svelte";
  import GraphView from "../features/graph/GraphView.svelte";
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

  /** A tab goes among the others, or to the pane. It is not for what is in the pane. */
  function ours(event: DragEvent): boolean {
    if (!workspace.dragged) return false;
    const { target } = event;
    if (target instanceof Element && target.closest('[role="tablist"]')) {
      over = false;
      return false;
    }
    event.preventDefault();
    event.stopPropagation();
    return true;
  }

  function dragOver(event: DragEvent) {
    if (!ours(event)) return;
    over = droppable;
    if (event.dataTransfer) event.dataTransfer.dropEffect = droppable ? "move" : "none";
  }

  function drop(event: DragEvent) {
    if (!ours(event)) return;
    const { dragged } = workspace;
    over = false;
    if (!dragged || !droppable) return;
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
  bind:clientWidth={pane.width}
  bind:clientHeight={pane.height}
  ondragovercapture={dragOver}
  ondragleave={() => (over = false)}
  ondropcapture={drop}
>
  <!-- Those that show for a moment stay while the pointer is on them. -->
  <header
    onpointerenter={() => workspace.peeking && workspace.peek(true)}
    onpointerleave={() => workspace.peeking && workspace.peek()}
  >
    <Tabs {workspace} {pane} />
    <span class="space"></span>
    <button
      class="icon-button quiet split"
      aria-label="Split right"
      title="Split right ({describe("Mod+\\")})"
      onclick={() => {
        workspace.pane = pane;
        workspace.split(false);
      }}
    >
      <Columns2 size={16} />
    </button>
    {#if several}
      <button
        class="icon-button quiet"
        aria-label="Close pane"
        title="Close pane, and keep its tabs"
        onclick={() => workspace.closePane(pane)}
      >
        <SquareX size={16} />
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
        <PanelRight size={16} />
      </button>
    {/if}
  </header>
  <!-- In an order that stays, as moving an editor would scroll it. -->
  {#each pane.tabs.toSorted((a, b) => a.id - b.id) as buffer (buffer)}
    <Editor {workspace} {pane} {buffer} />
  {/each}
  {#if pane.view}
    {#key pane.view}
      {#if "turn" in pane.view}
        <TurnView {workspace} id={pane.view.turn} />
      {:else if "agent" in pane.view}
        <AgentView {workspace} id={pane.view.agent} />
      {:else if "graph" in pane.view}
        <GraphView {workspace} />
      {:else}
        <SettingsView {workspace} />
      {/if}
    {/key}
  {:else if !pane.tabs.length}
    <p class="empty" tabindex="-1">
      Open a note from the list, or press {describe("Mod+P")} to find one or {describe("Mod+N")} to create one.
      {#if workspace.closed.length}{describe("Mod+Shift+T")} opens the last one again.{/if}
    </p>
  {/if}
</div>

<style>
  .pane {
    position: relative;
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
    container: pane-bar / inline-size;
  }

  /* Its command and its shortcut still work. */
  @container pane-bar (max-width: 300px) {
    .split {
      display: none;
    }
  }

  .in-use header {
    box-shadow: inset 0 -1px 0 var(--accent);
  }

  @media (forced-colors: active) {
    .in-use header {
      border-bottom: 2px solid Highlight;
    }
  }

  .over::after {
    position: absolute;
    inset: 0;
    z-index: 3;
    border: 2px solid var(--accent);
    content: "";
    pointer-events: none;
  }

  header .icon-button {
    flex: none;
  }

  @media (hover: hover) {
    header:not(:hover, :focus-within) .quiet {
      opacity: 0;
    }
  }

  .space {
    flex: 0 1000 auto;
    margin-left: auto;
  }

  [aria-pressed="true"] {
    background: var(--selected);
    color: var(--ink);
  }

  .empty:focus {
    outline: none;
  }

  .empty {
    margin: auto;
    padding: 24px;
    color: var(--muted);
    text-align: center;
  }
</style>
