<script lang="ts">
  import { tick } from "svelte";
  import Backlinks from "../features/backlinks/Backlinks.svelte";
  import Timeline from "../features/turn-timeline/Timeline.svelte";
  import type { DetailsPane, Workspace } from "./workspace.svelte";

  /** What there is to know about the active note. */
  const { workspace }: { workspace: Workspace } = $props();
  const PANES: { id: DetailsPane; name: string }[] = [
    { id: "backlinks", name: "Backlinks" },
    { id: "history", name: "History" },
  ];
  const name = $derived(PANES.find(({ id }) => id === workspace.details)?.name);
  let list: HTMLElement;

  async function keydown(event: KeyboardEvent) {
    if (event.key !== "ArrowRight" && event.key !== "ArrowLeft") return;
    event.preventDefault();
    workspace.details = workspace.details === "history" ? "backlinks" : "history";
    await tick();
    list.querySelector<HTMLElement>('[aria-selected="true"]')?.focus();
  }
</script>

<aside aria-label={name}>
  <div class="panes" role="tablist" aria-label="About this note" tabindex="-1" bind:this={list} onkeydown={keydown}>
    {#each PANES as { id, name } (id)}
      <button
        role="tab"
        id="details-tab-{id}"
        aria-selected={workspace.details === id}
        aria-controls="details"
        tabindex={workspace.details === id ? 0 : -1}
        onclick={() => (workspace.details = id)}>{name}</button
      >
    {/each}
  </div>
  <div class="pane" role="tabpanel" id="details" aria-labelledby="details-tab-{workspace.details}">
    {#if workspace.details === "backlinks"}
      <Backlinks {workspace} />
    {:else if workspace.activePath === null}
      <p>Open a note to see its history.</p>
    {:else}
      <Timeline {workspace} path={workspace.activePath} />
    {/if}
  </div>
</aside>

<style>
  aside {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    border-left: 1px solid var(--line);
    background: var(--panel);
  }

  .panes {
    display: flex;
    flex: none;
    align-items: center;
    gap: 2px;
    height: 38px;
    padding: 0 6px;
    border-bottom: 1px solid var(--line);
  }

  .panes button {
    padding: 4px 8px;
    border-radius: var(--radius);
    color: var(--muted);
  }

  .panes button:hover {
    background: var(--hover);
    color: var(--ink);
  }

  .panes [aria-selected="true"] {
    background: var(--selected);
    color: var(--ink);
  }

  .pane {
    flex: 1;
    min-height: 0;
    padding: 6px 6px 24px;
    overflow-y: auto;
  }

  p {
    margin: 0;
    padding: 4px 8px;
    color: var(--muted);
  }
</style>
