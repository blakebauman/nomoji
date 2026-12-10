<script lang="ts">
  import Waypoints from "@lucide/svelte/icons/waypoints";
  import Bot from "@lucide/svelte/icons/bot";
  import Files from "@lucide/svelte/icons/files";
  import History from "@lucide/svelte/icons/rotate-ccw-clock";
  import Inbox from "@lucide/svelte/icons/inbox";
  import SearchIcon from "@lucide/svelte/icons/search";
  import TagsIcon from "@lucide/svelte/icons/tags";
  import PluginIcon from "../../plugin-host/PluginIcon.svelte";
  import { type Component, tick } from "svelte";
  import type { Workspace } from "../../workspace/workspace.svelte";
  import AgentList from "../agents/AgentList.svelte";
  import ReviewInbox from "../review-inbox/ReviewInbox.svelte";
  import Timeline from "../turn-timeline/Timeline.svelte";
  import Explorer from "../explorer/Explorer.svelte";
  import Search from "../search/Search.svelte";
  import Shown from "../../plugin-host/Shown.svelte";
  import Tags from "../tags/Tags.svelte";

  const { workspace }: { workspace: Workspace } = $props();

  const PANES = [
    { id: "files", name: "Files", icon: Files },
    { id: "search", name: "Search", icon: SearchIcon },
    { id: "tags", name: "Tags", icon: TagsIcon },
    { id: "history", name: "History", icon: History },
    { id: "review", name: "Review", icon: Inbox },
    { id: "agents", name: "Agents", icon: Bot },
  ] as const;
  type Pane = (typeof PANES)[number]["id"];
  interface Tab {
    id: string;
    name: string;
    /** The path of one, if a plugin gave it. */
    icon: Component<{ size?: number }> | string;
  }

  const { plugins } = $derived(workspace);
  const added = $derived(plugins.views.all);
  const tabs = $derived<Tab[]>([
    ...PANES,
    ...added.map(({ key, item: { name, icon } }) => ({ id: key, name, icon })),
  ]);

  const counts = $derived<Record<string, number>>({
    review: workspace.unreviewed.length,
    agents: workspace.agents.approvals.length,
  });
  let wanted = $state<string>("files");
  // A plugin's view can go away.
  const pane = $derived(tabs.some(({ id }) => id === wanted) ? wanted : "files");
  let explorer = $state<Explorer>();
  let search = $state<Search>();
  let list: HTMLElement;

  async function show(next: string) {
    workspace.sidebar = true;
    wanted = next;
    await tick();
  }

  async function showSearch(query?: string) {
    await show("search");
    await search?.show(query);
  }

  /** Shows a pane and takes the keyboard there. */
  async function goTo(next: string) {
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
      ...added.map(({ key, plugin, item }) => ({
        id: `sidebar.${key}`,
        name: `${plugins.nameOf(plugin)}: Show ${item.name}`,
        run: () => goTo(key),
      })),
      ...plugins.ribbon.all.map(({ key, plugin, item }) => ({
        id: `ribbon.${key}`,
        name: `${plugins.nameOf(plugin)}: ${item.name}`,
        run: () => item.run(),
      })),
    ]);
  });

  async function keydown(event: KeyboardEvent) {
    const step = { ArrowRight: 1, ArrowLeft: -1 }[event.key];
    if (!step) return;
    event.preventDefault();
    const at = tabs.findIndex(({ id }) => id === pane);
    wanted = tabs[(at + step + tabs.length) % tabs.length]?.id ?? pane;
    await tick();
    list.querySelector<HTMLElement>('[aria-selected="true"]')?.focus();
  }
</script>

<div class="sidebar" hidden={!workspace.sidebar}>
  <div class="ribbon">
  <div class="panes" role="tablist" aria-label="Sidebar" tabindex="-1" bind:this={list} onkeydown={keydown}>
    {#each tabs as { id, name, icon } (id)}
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
        onclick={() => (id === "search" ? showSearch() : (wanted = id))}
      >
        {#if typeof icon === "string"}
          <PluginIcon path={icon} />
        {:else}
          {@const Icon = icon}
          <Icon size={16} />
        {/if}
        {#if count}<span class="count" aria-hidden="true">{count > 99 ? "99+" : count}</span>{/if}
      </button>
    {/each}
  </div>
  <button class="icon-button" aria-label="Graph" title="Graph" onclick={() => workspace.showGraph()}>
    <Waypoints size={16} />
  </button>
  {#each plugins.ribbon.all as { key, item } (key)}
    <button class="icon-button" aria-label={item.name} title={item.name} onclick={() => item.run()}>
      <PluginIcon path={item.icon} />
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
  {#each added as { key, item } (key)}
    <div class="pane list" role="tabpanel" id="pane-{key}" aria-labelledby="pane-tab-{key}" hidden={pane !== key}>
      {#if pane === key}
        <Shown show={item.show} />
      {/if}
    </div>
  {/each}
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

  .ribbon {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    align-items: center;
    gap: 2px;
    min-height: 38px;
    padding: 0 6px;
    border-bottom: 1px solid var(--line);
  }

  .panes {
    display: flex;
    flex-wrap: wrap;
    gap: 2px;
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
