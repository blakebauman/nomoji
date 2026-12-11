<script lang="ts">
  import { events } from "@nomoji/ipc";
  import { untrack } from "svelte";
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

  const viewing = () => workspace.pane.view !== null;
  const several = () => workspace.pane.tabs.length > 1;

  function cycleTabs(step: number) {
    // What is over a note is not a tab, so this goes back to the one under it.
    if (viewing()) return workspace.hideView();
    workspace.cycleTabs(step);
    workspace.peek();
    workspace.focusEditor();
  }

  /** The last, for 9. */
  function goToTab(number: number) {
    const { tabs } = workspace.pane;
    const tab = number === 9 ? tabs.at(-1) : tabs[number - 1];
    if (!tab) return;
    workspace.activePath = tab.path;
    workspace.peek();
    workspace.focusEditor();
  }

  async function closeNow() {
    if (viewing()) return workspace.hideView();
    const { active } = workspace;
    if (active) {
      if (!(await workspace.closeTab(active.path))) return;
      workspace.peek();
    } else if (split()) workspace.closePane();
    await workspace.focusNote();
  }

  /** One at a time, as a tab may have to be saved first. */
  const close = () => workspace.inTurn(closeNow);

  async function reopen() {
    await workspace.reopenTab();
    workspace.peek();
  }

  async function closeOthers(which: (at: number, active: number) => boolean) {
    const { tabs, active } = workspace.pane;
    const index = active ? tabs.indexOf(active) : -1;
    if (await workspace.closeTabs(tabs.filter((_, at) => which(at, index)))) workspace.focusEditor();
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
      { id: "tab.close", name: "Close tab", shortcut: "Mod+W", when: () => open() || split() || viewing(), run: close },
      { id: "tab.reopen", name: "Reopen closed tab", shortcut: "Mod+Shift+T", when: () => workspace.closed.length > 0, run: reopen },
      { id: "tab.others", name: "Close other tabs", when: several, run: () => closeOthers((at, active) => at !== active) },
      { id: "tab.after", name: "Close tabs to the right", when: several, run: () => closeOthers((at, active) => at > active) },
      { id: "tab.keep", name: "Keep tab open", when: () => workspace.active !== null && workspace.pane.preview === workspace.active, run: () => workspace.active && workspace.keep(workspace.active) },
      { id: "tab.left", name: "Move tab left", when: several, run: () => workspace.shiftTab(-1) },
      { id: "tab.right", name: "Move tab right", when: several, run: () => workspace.shiftTab(1) },
      { id: "tab.next", name: "Next tab", shortcut: "Ctrl+Tab", also: ["Mod+Shift+]"], when: open, run: () => cycleTabs(1) },
      { id: "tab.previous", name: "Previous tab", shortcut: "Ctrl+Shift+Tab", also: ["Mod+Shift+["], when: open, run: () => cycleTabs(-1) },
      ...[1, 2, 3, 4, 5, 6, 7, 8, 9].map((number) => ({
        id: `tab.${number}`,
        name: `Go to tab ${number}`,
        shortcut: `Mod+${number}`,
        hidden: true,
        when: open,
        run: () => goToTab(number),
      })),
      { id: "tab.move", name: "Move tab to the next pane", when: () => open() && split(), run: moveToNextPane },
      { id: "pane.right", name: "Split right", shortcut: "Mod+\\", run: () => workspace.split(false) },
      { id: "pane.down", name: "Split down", shortcut: "Mod+Shift+\\", run: () => workspace.split(true) },
      { id: "pane.close", name: "Close pane", when: split, run: () => workspace.closePane() },
      { id: "pane.next", name: "Next pane", shortcut: "Mod+Alt+ArrowRight", when: split, run: () => workspace.cyclePanes(1) },
      { id: "pane.previous", name: "Previous pane", shortcut: "Mod+Alt+ArrowLeft", when: split, run: () => workspace.cyclePanes(-1) },
      { id: "details.backlinks", name: "Show or hide backlinks", shortcut: "Mod+Shift+B", run: () => toggle("backlinks") },
      { id: "details.history", name: "Show or hide the note's history", shortcut: "Mod+Shift+H", run: () => toggle("history") },
      { id: "details.graph", name: "Show or hide the note's graph", run: () => toggle("graph") },
      { id: "bare", name: "Show only the note, or everything", shortcut: "Mod+.", run: () => workspace.toggleBare() },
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

  $effect(() => workspace.settleBare());

  $effect(() => {
    void [workspace.unreviewed, workspace.tabs.map(({ path }) => path)];
    untrack(() => workspace.traceChanges());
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

  /** Whether something has the keyboard to itself. */
  const busy = () => !showing || document.querySelector("dialog[open]") !== null;

  // From the menu bar.
  $effect(() => {
    const listening = events.menuChosen.listen(({ payload }) => {
      if (!busy()) workspace.commands.run(payload.id);
    });
    return () => {
      listening.then((stop) => stop());
    };
  });

  /** How long something stays that there is nothing to do about. */
  const NOTICE = 6000;

  function dismiss() {
    workspace.notice = workspace.error = null;
    return workspace.focusNote();
  }

  $effect(() => {
    const { notice } = workspace;
    if (!notice || notice.action) return;
    const timer = setTimeout(() => (workspace.notice = null), NOTICE);
    return () => clearTimeout(timer);
  });

  function shortcut(event: KeyboardEvent) {
    if (event.defaultPrevented || busy()) return;
    if (workspace.commands.press(event)) event.preventDefault();
  }
</script>

<svelte:window onkeydown={shortcut} onblur={() => workspace.saveAll()} />

{#if showing}
  <div class="workspace" class:sidebar={workspace.sidebar} style:--sidebar="{workspace.sidebarWidth}px" class:details={workspace.details !== null} class:bare={workspace.bare} class:needed={workspace.agents.approvals.length > 0} class:peeking={workspace.peeking} class:unsaved={workspace.unsaved}>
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

<!-- Always here, so that what comes into it is announced. -->
<div role="status">
{#if workspace.notice && !workspace.error}
  {@const { text, action } = workspace.notice}
  <div class="notice said">
    <span>{text}</span>
    {#if action}
      <button
        class="button"
        onclick={() => {
          const { run } = action;
          workspace.notice = null;
          run();
        }}>{action.name}</button
      >
    {/if}
    <button class="icon-button" aria-label="Dismiss" onclick={dismiss}>
      <X size={14} />
    </button>
  </div>
{/if}
</div>

{#if workspace.error}
  <div class="notice" role="alert">
    <span>{workspace.error}</span>
    <button class="icon-button" aria-label="Dismiss" onclick={dismiss}>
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
    background: var(--panel);
  }

  /* An approval brings back the strip of icons, which says that one waits. */
  .workspace.bare:not(.needed) {
    --rail: 6px;
  }

  .workspace.bare:not(.needed) > :global(.sidebar) {
    visibility: hidden;
  }

  .workspace.bare > :global(footer) {
    display: none;
  }

  /* A note that is not saved brings back the tabs. */
  .workspace.bare:not(.unsaved) > :global(main .pane > header) {
    display: none;
  }

  /* Over the note, so that it stays where it is. */
  .workspace.bare.peeking:not(.unsaved) > :global(main .pane > header) {
    position: absolute;
    inset: 0 0 auto;
    z-index: 2;
    display: flex;
    border-bottom: 1px solid var(--line);
    background: var(--bg);
  }

  .workspace.bare > :global(main .pane.in-use::before) {
    position: absolute;
    inset: 0 0 auto;
    z-index: 2;
    height: 2px;
    background: var(--accent);
    content: "";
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

  .workspace > :global(.sidebar) {
    grid-area: 2 / 1;
  }

  .workspace > :global(main) {
    grid-area: 2 / 2;
  }

  /* With no room beside the note, the details come over it. */
  @media (max-width: 640px) {
    .workspace.details {
      --about: 0px;
    }

    .workspace > :global(aside) {
      z-index: 2;
      grid-row: 2;
      grid-column: 2;
      justify-self: end;
      width: min(210px, 100% - 12px);
      margin: 38px 12px 12px 0;
      overflow: hidden;
      border-radius: var(--radius-popup);
      background: var(--popover);
      box-shadow: var(--shadow-menu);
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
    border-radius: var(--radius-popup);
    background: var(--popover);
    box-shadow: var(--shadow-menu);
  }

  .said {
    align-items: center;
    border-color: var(--line);
  }

  .notice span {
    padding: 4px 0;
    overflow-wrap: anywhere;
  }
</style>
