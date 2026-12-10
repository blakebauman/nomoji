<script lang="ts">
  import { tick } from "svelte";
  import type { Workspace } from "../../workspace/workspace.svelte";
  import AgentList from "../agents/AgentList.svelte";
  import ReviewInbox from "../review-inbox/ReviewInbox.svelte";
  import Timeline from "../turn-timeline/Timeline.svelte";
  import Explorer from "../explorer/Explorer.svelte";
  import Search from "../search/Search.svelte";
  import Tags from "../tags/Tags.svelte";

  const { workspace }: { workspace: Workspace } = $props();

  const PANES = [
    { id: "files", name: "Files", icon: "M1.5 13V3h4.2l1.5 2h7.3v8z" },
    { id: "search", name: "Search", icon: "M11.5 7a4.5 4.5 0 1 1-9 0 4.5 4.5 0 0 1 9 0zM10.3 10.3 14 14" },
    { id: "tags", name: "Tags", icon: "M6.5 2 5 14M11 2 9.5 14M2.5 5.5h11M2.5 10.5h11" },
    { id: "history", name: "History", icon: "M2.6 5.2A6 6 0 1 1 2 8M2.2 2.2v3.2h3.2M8 4.5V8l2.5 1.5" },
    { id: "review", name: "Review", icon: "M1.5 9.5h4l1 2h3l1-2h4M3.5 2.5h9l2 7v4h-13v-4z" },
    { id: "agents", name: "Agents", icon: "M3 6.5h10v7H3zM8 6.5V3M6.5 2.5h3M6 9.5v1M10 9.5v1" },
  ] as const;
  type Pane = (typeof PANES)[number]["id"];

  const counts = $derived<Partial<Record<Pane, number>>>({
    review: workspace.unreviewed.length,
    agents: workspace.agents.approvals.length,
  });
  let pane = $state<Pane>("files");
  let explorer = $state<Explorer>();
  let search = $state<Search>();
  let list: HTMLElement;

  async function show(next: Pane) {
    workspace.sidebar = true;
    pane = next;
    await tick();
  }

  async function showSearch(query?: string) {
    await show("search");
    await search?.show(query);
  }

  /** Shows a pane and takes the keyboard there. */
  async function goTo(next: Pane) {
    await show(next);
    if (next === "files") explorer?.focusTree();
    else list.querySelector<HTMLElement>('[aria-selected="true"]')?.focus();
  }

  async function showAgents() {
    await goTo("agents");
    const [next] = workspace.agents.approvals;
    if (next) workspace.showAgent(next.actor.id);
  }

  async function onFile(action: (explorer: Explorer) => unknown) {
    await show("files");
    if (explorer) action(explorer);
  }

  $effect(() => {
    const path = () => workspace.activePath;
    const open = () => path() !== null;
    return workspace.commands.register([
      { id: "sidebar", name: "Show or hide the sidebar", shortcut: "Mod+Shift+L", run: () => (workspace.sidebar = !workspace.sidebar) },
      { id: "sidebar.files", name: "Show files", run: () => goTo("files") },
      { id: "sidebar.search", name: "Search all notes", shortcut: "Mod+Shift+F", run: () => showSearch() },
      { id: "sidebar.tags", name: "Show tags", run: () => goTo("tags") },
      { id: "sidebar.history", name: "Show the vault's history", run: () => goTo("history") },
      { id: "sidebar.review", name: "Review agents' changes", shortcut: "Mod+Shift+E", run: () => goTo("review") },
      { id: "sidebar.agents", name: "Show agents", shortcut: "Mod+Shift+A", run: showAgents },
      { id: "agent.new", name: "New agent", run: () => workspace.showAgent(null) },
      { id: "note.new", name: "New note", shortcut: "Mod+N", run: () => onFile((explorer) => explorer.newNote()) },
      { id: "folder.new", name: "New folder", run: () => onFile((explorer) => explorer.newFolder()) },
      { id: "note.rename", name: "Rename note", when: open, run: () => onFile((explorer) => explorer.startRenaming(path() ?? undefined)) },
      { id: "note.trash", name: "Move note to the trash", when: open, run: () => {
        const trashed = path();
        if (trashed !== null) workspace.trash(trashed);
      } },
      ...workspace.agents.list.map(({ settings: { id, name } }) => ({
        id: `agent:${id}`,
        name: `Agent: ${name}`,
        run: () => workspace.showAgent(id),
      })),
    ]);
  });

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

<div class="sidebar" hidden={!workspace.sidebar}>
  <div class="panes" role="tablist" aria-label="Sidebar" tabindex="-1" bind:this={list} onkeydown={keydown}>
    {#each PANES as { id, name, icon } (id)}
      {@const count = counts[id] ?? 0}
      <button
        class="icon-button"
        role="tab"
        id="pane-tab-{id}"
        aria-selected={id === pane}
        aria-controls="pane-{id}"
        aria-label={count ? `${name}, ${count} waiting` : name}
        title={name}
        tabindex={id === pane ? 0 : -1}
        onclick={() => (id === "search" ? showSearch() : (pane = id))}
      >
        <svg viewBox="0 0 16 16" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.3" aria-hidden="true">
          <path d={icon} />
        </svg>
        {#if count}<span class="count" aria-hidden="true">{count > 99 ? "99+" : count}</span>{/if}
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
  <div class="pane list" role="tabpanel" id="pane-history" aria-labelledby="pane-tab-history" hidden={pane !== "history"}>
    {#if pane === "history"}
      <Timeline {workspace} path={null} />
    {/if}
  </div>
  <div class="pane list" role="tabpanel" id="pane-review" aria-labelledby="pane-tab-review" hidden={pane !== "review"}>
    <ReviewInbox {workspace} />
  </div>
  <div class="pane list" role="tabpanel" id="pane-agents" aria-labelledby="pane-tab-agents" hidden={pane !== "agents"}>
    <AgentList {workspace} />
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

  .sidebar[hidden] {
    display: none;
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

  .list {
    display: block;
    padding: 6px 6px 24px;
    overflow-y: auto;
  }

  .icon-button {
    position: relative;
  }

  .count {
    position: absolute;
    top: 0;
    right: 0;
    min-width: 13px;
    padding: 0 3px;
    border-radius: 7px;
    background: var(--accent);
    color: var(--on-accent);
    font-size: 9px;
    font-weight: 600;
    line-height: 13px;
    text-align: center;
  }

  .pane[hidden] {
    display: none;
  }
</style>
