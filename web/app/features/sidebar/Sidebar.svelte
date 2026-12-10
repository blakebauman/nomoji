<script lang="ts">
  import { tick } from "svelte";
  import type { Workspace } from "../../workspace/workspace.svelte";
  import Explorer from "../explorer/Explorer.svelte";
  import Search from "../search/Search.svelte";
  import Tags from "../tags/Tags.svelte";

  const { workspace }: { workspace: Workspace } = $props();

  const PANES = [
    { id: "files", name: "Files", icon: "M1.5 13V3h4.2l1.5 2h7.3v8z" },
    { id: "search", name: "Search", icon: "M11.5 7a4.5 4.5 0 1 1-9 0 4.5 4.5 0 0 1 9 0zM10.3 10.3 14 14" },
    { id: "tags", name: "Tags", icon: "M6.5 2 5 14M11 2 9.5 14M2.5 5.5h11M2.5 10.5h11" },
  ] as const;
  type Pane = (typeof PANES)[number]["id"];

  let pane = $state<Pane>("files");
  let explorer = $state<Explorer>();
  let search = $state<Search>();
  let list: HTMLElement;

  export async function newNote() {
    pane = "files";
    await tick();
    await explorer?.newNote();
  }

  export async function showSearch(query?: string) {
    pane = "search";
    await search?.show(query);
  }

  async function keydown(event: KeyboardEvent) {
    const step = { ArrowRight: 1, ArrowLeft: -1 }[event.key];
    if (!step) return;
    event.preventDefault();
    const at = PANES.findIndex(({ id }) => id === pane);
    pane = PANES[(at + step + PANES.length) % PANES.length]?.id ?? pane;
    await tick();
    list.querySelector<HTMLElement>('[aria-selected="true"]')?.focus();
  }
</script>

<div class="sidebar">
  <div class="panes" role="tablist" aria-label="Sidebar" tabindex="-1" bind:this={list} onkeydown={keydown}>
    {#each PANES as { id, name, icon } (id)}
      <button
        class="icon-button"
        role="tab"
        id="pane-tab-{id}"
        aria-selected={id === pane}
        aria-controls="pane-{id}"
        aria-label={name}
        title={name}
        tabindex={id === pane ? 0 : -1}
        onclick={() => (id === "search" ? showSearch() : (pane = id))}
      >
        <svg viewBox="0 0 16 16" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.3" aria-hidden="true">
          <path d={icon} />
        </svg>
      </button>
    {/each}
  </div>
  <div class="pane" role="tabpanel" id="pane-files" aria-labelledby="pane-tab-files" hidden={pane !== "files"}>
    <Explorer bind:this={explorer} {workspace} />
  </div>
  <div class="pane" role="tabpanel" id="pane-search" aria-labelledby="pane-tab-search" hidden={pane !== "search"}>
    <Search bind:this={search} {workspace} />
  </div>
  <div class="pane" role="tabpanel" id="pane-tags" aria-labelledby="pane-tab-tags" hidden={pane !== "tags"}>
    {#if pane === "tags"}
      <Tags {workspace} onchoose={(tag) => showSearch(`tag:${tag}`)} />
    {/if}
  </div>
</div>

<style>
  .sidebar {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    border-right: 1px solid var(--line);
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

  .panes [aria-selected="true"] {
    background: var(--selected);
    color: var(--ink);
  }

  .pane {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
  }

  .pane[hidden] {
    display: none;
  }
</style>
