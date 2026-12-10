<script lang="ts">
  import X from "@lucide/svelte/icons/x";
  import MoveNote from "../features/explorer/MoveNote.svelte";
  import Palette from "../features/palette/Palette.svelte";
  import QuickSwitcher from "../features/quick-switcher/QuickSwitcher.svelte";
  import { THEMES } from "../features/settings/themes";
  import TitleBar from "../features/title-bar/TitleBar.svelte";
  import StatusBar from "../plugin-host/StatusBar.svelte";
  import Sidebar from "../features/sidebar/Sidebar.svelte";
  import Details from "./Details.svelte";
  import LinkPrompt from "./LinkPrompt.svelte";
  import Panes from "./Panes.svelte";
  import Welcome from "./Welcome.svelte";
  import { type DetailsPane, Workspace } from "./workspace.svelte";

  const workspace = new Workspace();
  $effect(() => workspace.start());

  let switcher = $state<QuickSwitcher>();
  let palette = $state<Palette>();
  let mover = $state<MoveNote>();

  const showing = $derived(
    workspace.vault !== null && workspace.opening === null && workspace.largeFolder === null,
  );
  const open = () => workspace.active !== null;
  const split = () => workspace.panes.length > 1;

  function toggle(pane: DetailsPane) {
    workspace.details = workspace.details === pane ? null : pane;
  }

  const FORMATS = [
    { id: "bold", name: "Bold", shortcut: "Mod+B" },
    { id: "italic", name: "Italic", shortcut: "Mod+I" },
    { id: "strike", name: "Strikethrough", shortcut: "Mod+Shift+X" },
    { id: "code", name: "Code" },
    { id: "math", name: "Math" },
    { id: "link", name: "Link", shortcut: "Mod+K" },
    { id: "clear", name: "Clear formatting" },
  ] as const;
  const MODES = [
    { id: "focus", name: "Focus mode", shortcut: "Mod+Shift+J" },
    { id: "typewriter", name: "Typewriter mode" },
    { id: "source", name: "Source mode", shortcut: "Mod+E" },
  ] as const;

  function cycleTabs(step: number) {
    workspace.cycleTabs(step);
    workspace.focusEditor();
  }

  async function close() {
    const { active } = workspace;
    if (active) await workspace.closeTab(active.path);
    else if (split()) await workspace.closePane();
    await workspace.focusEditor();
  }

  function moveToNextPane() {
    const { panes, pane, active } = workspace;
    const next = panes[(panes.indexOf(pane) + 1) % panes.length];
    if (active && next) workspace.moveTab(active, pane, next);
  }

  $effect(() => {
    if (!showing) return;
    return workspace.commands.register([
      { id: "palette", name: "Show all commands", shortcut: "Mod+Shift+P", run: () => palette?.show() },
      { id: "note.go", name: "Go to note", shortcut: "Mod+P", run: () => switcher?.show() },
      { id: "note.move", name: "Move note to a folder", when: open, run: () => mover?.show() },
      { id: "tab.close", name: "Close tab", shortcut: "Mod+W", when: () => open() || split(), run: close },
      { id: "tab.next", name: "Next tab", shortcut: "Ctrl+Tab", when: open, run: () => cycleTabs(1) },
      { id: "tab.previous", name: "Previous tab", shortcut: "Ctrl+Shift+Tab", when: open, run: () => cycleTabs(-1) },
      { id: "tab.move", name: "Move tab to the next pane", when: () => open() && split(), run: moveToNextPane },
      { id: "pane.right", name: "Split right", shortcut: "Mod+\\", run: () => workspace.split(false) },
      { id: "pane.down", name: "Split down", shortcut: "Mod+Shift+\\", run: () => workspace.split(true) },
      { id: "pane.close", name: "Close pane", when: split, run: () => workspace.closePane() },
      { id: "pane.next", name: "Next pane", shortcut: "Mod+Alt+ArrowRight", when: split, run: () => workspace.cyclePanes(1) },
      { id: "pane.previous", name: "Previous pane", shortcut: "Mod+Alt+ArrowLeft", when: split, run: () => workspace.cyclePanes(-1) },
      { id: "details.backlinks", name: "Show or hide backlinks", shortcut: "Mod+Shift+B", run: () => toggle("backlinks") },
      { id: "details.history", name: "Show or hide the note's history", shortcut: "Mod+Shift+H", run: () => toggle("history") },
      { id: "details.graph", name: "Show or hide the note's graph", run: () => toggle("graph") },
      { id: "graph", name: "Show the vault's graph", shortcut: "Mod+Shift+G", run: () => workspace.showGraph() },
      { id: "settings", name: "Settings", shortcut: "Mod+,", run: () => workspace.showSettings() },
      ...FORMATS.map(({ id, name, ...rest }) => ({
        id: `format.${id}`,
        name: `Format: ${name}`,
        ...rest,
        when: () => open() && workspace.pane.view === null,
        run: () => workspace.format(id),
      })),
      ...MODES.map(({ id, name, ...rest }) => ({
        id: `mode.${id}`,
        name: `${name}: turn on or off`,
        ...rest,
        run: () => {
          workspace.modes[id] = !workspace.modes[id];
        },
      })),
      ...THEMES.map(({ id, name }) => ({
        id: `theme.${id}`,
        name: `Theme: ${name}`,
        run: () => workspace.settings.change({ theme: id }),
      })),
      { id: "vault.open", name: "Open another folder", run: () => workspace.pickVault() },
      { id: "vault.close", name: "Close vault", run: () => workspace.closeVault() },
      ...workspace.recentVaults.map(({ name, path }) => ({
        id: `vault.open:${path}`,
        // Two can have the same name.
        name: `Open vault: ${workspace.recentVaults.some((other) => other.name === name && other.path !== path) ? path : name}`,
        run: () => workspace.openVault(path, false),
      })),
    ]);
  });

  $effect(() => {
    const { plugins } = workspace;
    if (!showing) return;
    return workspace.commands.register(
      plugins.commands.all.map(({ plugin, item }) => ({
        ...item,
        id: `plugin:${plugin}:${item.id}`,
        name: `${plugins.nameOf(plugin)}: ${item.name}`,
        added: true,
      })),
    );
  });

  $effect(() => {
    void workspace.plugins.tools.all;
    if (workspace.vault) workspace.plugins.offerTools();
  });

  $effect(() => {
    void workspace.arrangement;
    workspace.saveLayoutSoon();
  });

  $effect(() => {
    const { theme, textSize, lineWidth } = workspace.settings.values;
    const { style, dataset } = document.documentElement;
    dataset.theme = theme;
    style.colorScheme = THEMES.find(({ id }) => id === theme)?.scheme ?? "";
    style.setProperty("--text-size", `${textSize}px`);
    style.setProperty("--line-width", `${lineWidth}px`);
  });

  $effect(() => {
    const { snippets, enabled } = workspace.settings;
    const styles = snippets
      .filter(({ name }) => enabled.includes(name))
      .map(({ css }) => {
        const style = document.createElement("style");
        style.textContent = css;
        document.head.append(style);
        return style;
      });
    return () => {
      for (const style of styles) style.remove();
    };
  });

  function shortcut(event: KeyboardEvent) {
    if (!showing || event.defaultPrevented || document.querySelector("dialog[open]")) return;
    if (workspace.commands.press(event)) event.preventDefault();
  }
</script>

<svelte:window onkeydown={shortcut} onblur={() => workspace.saveAll()} />

{#if showing}
  <div class="workspace" class:sidebar={workspace.sidebar} style:--sidebar="{workspace.sidebarWidth}px" class:details={workspace.details !== null}>
    <TitleBar {workspace} />
    <Sidebar {workspace} />
    <Panes {workspace} />
    {#if workspace.details}
      <Details {workspace} />
    {/if}
    <StatusBar plugins={workspace.plugins} />
  </div>
  <QuickSwitcher bind:this={switcher} {workspace} />
  <Palette bind:this={palette} {workspace} />
  <MoveNote bind:this={mover} {workspace} />
{:else if workspace.ready || workspace.opening}
  <div class="drag" data-tauri-drag-region></div>
  <Welcome {workspace} />
{/if}

<p class="announce" aria-live="polite">
  {workspace.agents.approvals.length ? `${workspace.agents.approvals.length} waiting for your approval` : ""}
</p>

{#if workspace.linkPrompt}
  <LinkPrompt prompt={workspace.linkPrompt} />
{/if}

{#if workspace.error}
  <div class="notice" role="alert">
    <span>{workspace.error}</span>
    <button class="icon-button" aria-label="Dismiss" onclick={() => (workspace.error = null)}>
      <X size={14} />
    </button>
  </div>
{/if}

<style>
  .workspace {
    --rail: 45px;
    --side: 0px;
    --about: 0px;
    display: grid;
    grid-template-columns: calc(var(--rail) + var(--side)) minmax(0, 1fr) var(--about);
    grid-template-rows: auto minmax(0, 1fr) auto;
    height: 100%;
  }

  .workspace.sidebar {
    --side: min(var(--sidebar), 45vw);
  }

  .workspace.details {
    --about: clamp(150px, 24vw, 280px);
  }

  @media (max-width: 700px) {
    .workspace.sidebar {
      --side: min(var(--sidebar), 34vw);
    }
  }

  /* Where a Mac's title bar would be. */
  .drag {
    position: fixed;
    inset: 0 0 auto;
    height: 28px;
  }

  .announce {
    position: fixed;
    width: 1px;
    height: 1px;
    margin: 0;
    overflow: hidden;
    clip-path: inset(50%);
  }

  .notice {
    position: fixed;
    right: 16px;
    bottom: 16px;
    z-index: var(--layer-notice);
    display: flex;
    align-items: start;
    gap: 8px;
    max-width: min(420px, calc(100vw - 32px));
    padding: 8px 8px 8px 12px;
    border: 1px solid var(--danger);
    border-radius: var(--radius);
    background: var(--bg);
  }

  .notice span {
    padding: 4px 0;
    overflow-wrap: anywhere;
  }
</style>
