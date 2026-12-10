<script lang="ts">
  import X from "@lucide/svelte/icons/x";
  import MoveNote from "../features/explorer/MoveNote.svelte";
  import Palette from "../features/palette/Palette.svelte";
  import QuickSwitcher from "../features/quick-switcher/QuickSwitcher.svelte";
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
      { id: "theme.system", name: "Theme: as the computer is set", run: () => workspace.settings.change({ theme: "system" }) },
      { id: "theme.light", name: "Theme: light", run: () => workspace.settings.change({ theme: "light" }) },
      { id: "theme.dark", name: "Theme: dark", run: () => workspace.settings.change({ theme: "dark" }) },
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
    const { style } = document.documentElement;
    style.colorScheme = theme === "system" ? "" : theme;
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
  <div class="workspace" class:sidebar={workspace.sidebar} class:details={workspace.details !== null}>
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
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    grid-template-rows: minmax(0, 1fr) auto;
    height: 100%;
  }

  .workspace.sidebar {
    grid-template-columns: clamp(180px, 24vw, 260px) minmax(0, 1fr);
  }

  .workspace.details {
    grid-template-columns: minmax(0, 1fr) clamp(180px, 24vw, 280px);
  }

  .workspace.sidebar.details {
    grid-template-columns: clamp(180px, 24vw, 260px) minmax(0, 1fr) clamp(180px, 24vw, 280px);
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
