<script lang="ts">
  import Waypoints from "@lucide/svelte/icons/waypoints";
  import Bot from "@lucide/svelte/icons/bot";
  import Files from "@lucide/svelte/icons/files";
  import History from "@lucide/svelte/icons/rotate-ccw-clock";
  import Heading from "@lucide/svelte/icons/heading";
  import Inbox from "@lucide/svelte/icons/inbox";
  import SearchIcon from "@lucide/svelte/icons/search";
  import SettingsIcon from "@lucide/svelte/icons/settings";
  import TagsIcon from "@lucide/svelte/icons/tags";
  import PluginIcon from "../../plugin-host/PluginIcon.svelte";
  import { type Component, tick } from "svelte";
  import { SIDEBAR, type Workspace } from "../../workspace/workspace.svelte";
  import AgentList from "../agents/AgentList.svelte";
  import ReviewInbox from "../review-inbox/ReviewInbox.svelte";
  import Timeline from "../turn-timeline/Timeline.svelte";
  import Explorer from "../explorer/Explorer.svelte";
  import Outline from "../outline/Outline.svelte";
  import Search from "../search/Search.svelte";
  import Shown from "../../plugin-host/Shown.svelte";
  import Tags from "../tags/Tags.svelte";

  const { workspace }: { workspace: Workspace } = $props();

  const PANES = [
    { id: "files", name: "Files", icon: Files },
    { id: "search", name: "Search", icon: SearchIcon },
    { id: "outline", name: "Outline", icon: Heading },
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
      { id: "sidebar.outline", name: "Show the note's outline", run: () => goTo("outline") },
      { id: "sidebar.tags", name: "Show tags", run: () => goTo("tags") },
      { id: "sidebar.history", name: "Show the vault's history", run: () => goTo("history") },
      { id: "sidebar.review", name: "Review agents' changes", shortcut: "Mod+Shift+E", run: () => goTo("review") },
      { id: "sidebar.agents", name: "Show agents", shortcut: "Mod+Shift+A", run: showAgents },
      { id: "agent.new", name: "New agent", run: () => workspace.showAgent(null) },
      { id: "note.new", name: "New note", shortcut: "Mod+N", run: () => onFile((explorer) => explorer.newNote()) },
      { id: "folder.new", name: "New folder", run: () => onFile((explorer) => explorer.newFolder()) },
      { id: "note.rename", name: "Rename note", when: open, run: () => onFile((explorer) => explorer.startRenaming(path() ?? undefined)) },
      { id: "note.show", name: "Show note in the file list", when: open, run: () => onFile((explorer) => explorer.reveal(path())) },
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

  /** Shows a pane, or hides the one that shows. */
  function choose(id: string) {
    if (workspace.sidebar && id === pane) workspace.sidebar = false;
    else if (id === "search") showSearch();
    else show(id);
  }

  let dragged: { from: number; width: number } | null = null;

  function drag(event: PointerEvent) {
    if (dragged) workspace.resizeSidebar(dragged.width + event.clientX - dragged.from);
  }

  function resizeKey(event: KeyboardEvent) {
    const step = { ArrowRight: 10, ArrowLeft: -10 }[event.key];
    if (event.key === "Home") workspace.resizeSidebar(SIDEBAR.min);
    else if (event.key === "End") workspace.resizeSidebar(SIDEBAR.max);
    else if (step) workspace.resizeSidebar(workspace.sidebarWidth + step);
    else return;
    event.preventDefault();
  }

  async function keydown(event: KeyboardEvent) {
    const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
    if (!step) return;
    event.preventDefault();
    const at = tabs.findIndex(({ id }) => id === pane);
    wanted = tabs[(at + step + tabs.length) % tabs.length]?.id ?? pane;
    await tick();
    list.querySelector<HTMLElement>('[aria-selected="true"]')?.focus();
  }
</script>

<div class="sidebar">
  <div class="ribbon">
  <div class="panes" role="tablist" aria-orientation="vertical" aria-label="Sidebar" tabindex="-1" bind:this={list} onkeydown={keydown}>
    {#each tabs as { id, name, icon } (id)}
      {@const count = counts[id] ?? 0}
      <button
        class="icon-button"
        role="tab"
        id="pane-tab-{id}"
        aria-selected={workspace.sidebar && id === pane}
        aria-controls="pane-{id}"
        aria-label={count ? `${name}, ${count} waiting` : name}
        title={name}
        tabindex={id === pane ? 0 : -1}
        onclick={() => choose(id)}
      >
        {#if typeof icon === "string"}
          <PluginIcon path={icon} />
        {:else}
          {@const Icon = icon}
          <Icon size={18} />
        {/if}
        {#if count}<span class="count" aria-hidden="true">{count > 99 ? "99+" : count}</span>{/if}
      </button>
    {/each}
  </div>
  <button class="icon-button" aria-label="Graph" title="Graph" onclick={() => workspace.showGraph()}>
    <Waypoints size={18} />
  </button>
  {#each plugins.ribbon.all as { key, item } (key)}
    <button class="icon-button" aria-label={item.name} title={item.name} onclick={() => item.run()}>
      <PluginIcon path={item.icon} />
    </button>
  {/each}
  <button class="icon-button last" aria-label="Settings" title="Settings" onclick={() => workspace.showSettings()}>
    <SettingsIcon size={18} />
  </button>
  </div>
  <div class="panel" hidden={!workspace.sidebar}>
  <div class="pane" role="tabpanel" id="pane-files" aria-labelledby="pane-tab-files" hidden={pane !== "files"}>
    <Explorer bind:this={explorer} {workspace} />
  </div>
  <div class="pane" role="tabpanel" id="pane-search" aria-labelledby="pane-tab-search" hidden={pane !== "search"}>
    <Search bind:this={search} {workspace} />
  </div>
  <div class="pane list" role="tabpanel" id="pane-outline" aria-labelledby="pane-tab-outline" hidden={pane !== "outline"}>
    {#if pane === "outline" && workspace.sidebar}
      <Outline {workspace} />
    {/if}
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
  {#if workspace.sidebar}
    <!-- svelte-ignore a11y_no_noninteractive_element_interactions, a11y_no_noninteractive_tabindex -->
    <div
      class="edge"
      role="separator"
      aria-label="Resize the sidebar"
      aria-orientation="vertical"
      aria-valuenow={workspace.sidebarWidth}
      aria-valuemin={SIDEBAR.min}
      aria-valuemax={SIDEBAR.max}
      tabindex="0"
      onkeydown={resizeKey}
      onpointerdown={(event) => {
        event.preventDefault();
        event.currentTarget.setPointerCapture(event.pointerId);
        dragged = { from: event.clientX, width: workspace.sidebarWidth };
      }}
      onpointermove={drag}
      onlostpointercapture={() => (dragged = null)}
    ></div>
  {/if}
</div>

<style>
  .sidebar {
    position: relative;
    display: flex;
    min-width: 0;
    min-height: 0;
  }

  .ribbon {
    display: flex;
    flex: none;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    width: 45px;
    padding: 6px 0;
    overflow-y: auto;
    scrollbar-width: none;
  }

  .panes {
    display: flex;
    flex: none;
    flex-direction: column;
    gap: 4px;
  }

  .icon-button {
    position: relative;
    flex: none;
    width: 32px;
    height: 32px;
  }

  .last {
    margin-top: auto;
  }

  .panes [aria-selected="true"] {
    background: var(--selected);
    color: var(--accent);
  }

  .panel {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    font-size: 14px;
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

  .count {
    position: absolute;
    top: 0;
    right: 0;
    min-width: 15px;
    padding: 0 3px;
    border-radius: var(--radius-control);
    background: var(--accent);
    color: var(--on-accent);
    font-size: 10px;
    font-weight: 600;
    line-height: 15px;
    text-align: center;
  }

  .panel[hidden],
  .pane[hidden] {
    display: none;
  }

  .edge {
    position: absolute;
    z-index: 1;
    top: 0;
    right: -3px;
    bottom: 0;
    width: 6px;
    cursor: col-resize;
    touch-action: none;
  }

  .edge:hover,
  .edge:focus-visible {
    outline: none;
    background: linear-gradient(var(--accent)) center / 2px 100% no-repeat;
  }
</style>
