<script lang="ts">
  import ChevronDown from "@lucide/svelte/icons/chevron-down";
  import X from "@lucide/svelte/icons/x";
  import { tick } from "svelte";
  import type { Buffer } from "./buffer.svelte";
  import { describe } from "./commands.svelte";
  import Menu from "./Menu.svelte";
  import { splitName, title } from "./paths";
  import type { Pane, Workspace } from "./workspace.svelte";

  const { workspace, pane }: { workspace: Workspace; pane: Pane } = $props();
  let list = $state<HTMLElement>();
  let menu: Menu;
  let width = $state(0);
  /** Whether there are tabs out of sight at each end. */
  let more = $state({ before: false, after: false });
  /** Those that are not wholly in sight. */
  let hidden = $state.raw<Buffer[]>([]);
  /** The tab that one being dragged would go before. */
  let dropAt = $state<number | null>(null);
  /** Whether the menu of those out of sight is open. */
  let listing = $state(false);

  const inUse = $derived(workspace.pane === pane);
  const label = $derived(
    workspace.panes.length > 1
      ? `Open notes, pane ${workspace.panes.indexOf(pane) + 1} of ${workspace.panes.length}`
      : "Open notes",
  );

  /** A shorter name always shows in full. */
  const LONG = 16;

  /** What sets a tab apart, besides its title. */
  function notes(tab: Buffer): string[] {
    const by = workspace.changedBy.get(tab.path);
    return [
      ...(tab.unsaved ? ["not saved"] : []),
      ...(by === undefined ? [] : [`changed by ${by}, not reviewed yet`]),
    ];
  }

  function nameOf(tab: Buffer): string {
    const preview = pane.preview === tab ? "preview" : "";
    return [title(tab.path), workspace.folders.get(tab.path), ...notes(tab), preview]
      .filter(Boolean)
      .join(", ");
  }

  function tooltip(tab: Buffer): string {
    const all = [...notes(tab), ...(pane.preview === tab ? ["double-click to keep it open"] : [])];
    return all.length ? `${tab.path} (${all.join("; ")})` : tab.path;
  }

  function look() {
    if (!list) return;
    const { scrollLeft, scrollWidth, clientWidth } = list;
    more = { before: scrollLeft > 1, after: scrollLeft + clientWidth < scrollWidth - 1 };
    const { left, right } = list.getBoundingClientRect();
    const { children } = list;
    hidden = pane.tabs.filter((_, at) => {
      const box = children[at]?.getBoundingClientRect();
      return box && (box.left < left - 2 || box.right > right + 2);
    });
  }

  const at = $derived(pane.active ? pane.tabs.indexOf(pane.active) : -1);

  // Keeps the tab in use in sight, unless the user looks through the others.
  $effect(() => {
    void [pane.active?.path, pane.view, width];
    list?.children[at]?.scrollIntoView({ block: "nearest", inline: "nearest" });
  });

  $effect(() => {
    void [pane.active, pane.view, pane.tabs, pane.preview, width];
    void [workspace.folders, workspace.changedBy];
    look();
  });

  /** A wheel that turns only up and down goes along the tabs too. */
  function wheel(event: WheelEvent) {
    if (list && !event.shiftKey && Math.abs(event.deltaY) > Math.abs(event.deltaX)) {
      list.scrollLeft += event.deltaY;
    }
  }

  function show(tab: Buffer) {
    workspace.pane = pane;
    workspace.activePath = tab.path;
    return workspace.focusEditor();
  }

  async function focusTab() {
    await tick();
    list?.querySelector<HTMLElement>('[role="tab"][tabindex="0"]')?.focus();
  }

  async function keydown(event: KeyboardEvent, tab: Buffer) {
    if (event.key === "ContextMenu" || (event.shiftKey && event.key === "F10")) {
      const { left, bottom } = (event.currentTarget as HTMLElement).getBoundingClientRect();
      event.preventDefault();
      openMenu(tab, left, bottom + 2);
      return;
    }
    if (event.metaKey || event.ctrlKey || event.altKey || event.shiftKey) return;
    workspace.pane = pane;
    if (event.key === "ArrowRight") workspace.cycleTabs(1);
    else if (event.key === "ArrowLeft") workspace.cycleTabs(-1);
    else if (event.key === "Home") workspace.activePath = pane.tabs.at(0)?.path ?? null;
    else if (event.key === "End") workspace.activePath = pane.tabs.at(-1)?.path ?? null;
    else if (event.key === "Delete" || event.key === "Backspace") {
      event.preventDefault();
      if (!(await workspace.closeTab(tab.path, pane))) return;
      if (!pane.tabs.length) return workspace.focusNote();
    } else return;
    event.preventDefault();
    await focusTab();
  }

  async function close(tab: Buffer) {
    if (await workspace.closeTab(tab.path, pane)) await workspace.focusNote();
  }

  async function closeAll(tabs: Buffer[]) {
    if (await workspace.closeTabs(tabs, pane)) await workspace.focusNote();
  }

  function openMenu(tab: Buffer, x: number, y: number) {
    const at = pane.tabs.indexOf(tab);
    const others = pane.tabs.filter((other) => other !== tab);
    const after = pane.tabs.slice(at + 1);
    const { panes } = workspace;
    const next = panes[(panes.indexOf(pane) + 1) % panes.length];
    const items = [
      { name: "Close", detail: tab === pane.active && inUse ? describe("Mod+W") : "", run: () => close(tab) },
      ...(others.length ? [{ name: "Close others", run: () => closeAll(others) }] : []),
      ...(after.length ? [{ name: "Close to the right", run: () => closeAll(after) }] : []),
      ...(pane.preview === tab ? [{ name: "Keep open", run: () => workspace.keep(tab) }] : []),
      ...(next && next !== pane ? [{ name: "Move to the next pane", run: () => workspace.moveTab(tab, pane, next) }] : []),
      {
        name: "Show in files",
        run: async () => {
          await show(tab);
          workspace.commands.run("note.show");
        },
      },
    ];
    menu.open(x, y, items);
  }

  function openHidden(event: MouseEvent) {
    const button = event.currentTarget as HTMLElement;
    if (menu.closedBy(button)) return;
    const { left, bottom } = button.getBoundingClientRect();
    const items = hidden.map((tab) => ({
      name: title(tab.path),
      place: workspace.folders.get(tab.path),
      unsaved: tab.unsaved,
      run: () => show(tab),
    }));
    menu.open(left, bottom + 2, items);
    listing = true;
  }

  function dragOver(event: DragEvent) {
    if (!workspace.dragged || !list) return;
    event.preventDefault();
    if (event.dataTransfer) event.dataTransfer.dropEffect = "move";
    const at = [...list.children].findIndex((child) => {
      const { left, width } = child.getBoundingClientRect();
      return event.clientX < left + width / 2;
    });
    dropAt = at < 0 ? pane.tabs.length : at;
  }

  function drop(event: DragEvent) {
    const { dragged } = workspace;
    if (!dragged || dropAt === null) return;
    event.preventDefault();
    event.stopPropagation();
    workspace.moveTab(dragged.buffer, dragged.pane, pane, dropAt);
    workspace.dragged = dropAt = null;
  }
</script>

{#if pane.tabs.length}
  <div
    class="tabs"
    role="tablist"
    tabindex="-1"
    aria-label={label}
    class:before={more.before}
    class:after={more.after}
    bind:this={list}
    bind:clientWidth={width}
    onscroll={look}
    onwheel={wheel}
    ondragover={dragOver}
    ondragleave={() => (dropAt = null)}
    ondrop={drop}
  >
    {#each pane.tabs as tab, index (tab)}
      {@const selected = tab === pane.active && pane.view === null}
      {@const folder = workspace.folders.get(tab.path)}
      {@const [start, end] = splitName(title(tab.path))}
      <div
        class="tab"
        class:selected
        class:active={tab === pane.active}
        class:long={start.length + end.length + (folder?.length ?? 0) > LONG}
        class:in-use={inUse}
        class:preview={tab === pane.preview}
        class:dragged={workspace.dragged?.buffer === tab && workspace.dragged.pane === pane}
        class:drop-before={dropAt === index}
        class:drop-after={dropAt === pane.tabs.length && index === pane.tabs.length - 1}
        role="presentation"
        draggable="true"
        ondragstart={(event) => {
          workspace.dragged = { buffer: tab, pane };
          // Not as text, which could be dropped into a note.
          event.dataTransfer?.setData("application/x-nomoji-tab", "");
          if (event.dataTransfer) event.dataTransfer.effectAllowed = "move";
        }}
        ondragend={() => {
          workspace.dragged = dropAt = null;
        }}
        onmousedown={(event) => {
          // Or it would begin to scroll, or take the keyboard from where the menu gives it back.
          if (event.button !== 0 || event.ctrlKey) event.preventDefault();
        }}
        onauxclick={(event) => {
          if (event.button === 1) close(tab);
        }}
        oncontextmenu={(event) => {
          event.preventDefault();
          openMenu(tab, event.clientX, event.clientY);
        }}
      >
        <button
          class="name"
          role="tab"
          aria-label={nameOf(tab)}
          aria-selected={selected}
          aria-controls="note-{pane.id}-{tab.id}"
          aria-keyshortcuts="Delete Backspace"
          tabindex={tab === pane.active ? 0 : -1}
          title={tooltip(tab)}
          onclick={() => show(tab)}
          ondblclick={() => workspace.keep(tab)}
          onkeydown={(event) => keydown(event, tab)}
        >
          {#if tab.unsaved}<span class="unsaved"></span>{/if}
          {#if workspace.changedBy.has(tab.path)}<span class="changed"></span>{/if}
          <span class="title" dir="auto"><span>{start}</span>{#if end}<span class="end">{end}</span>{/if}</span>
          {#if folder}<span class="folder">{folder}</span>{/if}
          <span class="room"></span>
        </button>
        <!-- Assistive technology closes a tab with its keys, or a command. -->
        <button
          class="icon-button close"
          tabindex="-1"
          aria-hidden="true"
          title={selected && inUse ? `Close (${describe("Mod+W")})` : "Close"}
          onclick={() => close(tab)}
        >
          <X size={14} />
        </button>
      </div>
    {/each}
  </div>
  {#if hidden.length}
    <button
      class="hidden"
      aria-haspopup="menu"
      aria-expanded={listing}
      aria-label="{hidden.length} more open {hidden.length === 1 ? 'note' : 'notes'}{hidden.some((tab) => tab.unsaved) ? ', some not saved' : ''}"
      title="More open notes"
      onclick={openHidden}
    >
      {#if hidden.some((tab) => tab.unsaved)}<span class="unsaved"></span>{/if}
      {hidden.length}<ChevronDown size={14} />
    </button>
  {/if}
{/if}
<Menu label="Tabs" bind:this={menu} onclosed={() => (listing = false)} />

<style>
  .tabs {
    --fade-before: 0px;
    --fade-after: 0px;
    display: flex;
    flex: 1;
    align-items: center;
    gap: 3px;
    min-width: 0;
    height: 100%;
    padding: 0 4px;
    overflow-x: auto;
    /* So that the tab in use is clear of the fade. */
    scroll-padding: 0 min(28px, 8%);
    scrollbar-width: none;
    overscroll-behavior-x: contain;
    user-select: none;
    -webkit-user-select: none;
    mask-image: linear-gradient(
      to right,
      transparent,
      #000 var(--fade-before),
      #000 calc(100% - var(--fade-after)),
      transparent
    );
  }

  .before {
    --fade-before: min(24px, 8%);
  }

  .after {
    --fade-after: min(24px, 8%);
  }

  .tab {
    position: relative;
    display: flex;
    align-items: center;
    flex: 0 1 auto;
    min-width: max-content;
    max-width: min(220px, 100%);
    height: 30px;
    border-radius: var(--radius);
    color: var(--muted);
    font-weight: 500;
  }

  .tab:not(.long) .title,
  .tab:not(.long) .title > span {
    flex-shrink: 0;
    overflow: visible;
  }

  .long {
    min-width: min(150px, 84%);
  }

  .active {
    color: var(--ink);
  }

  /* Between two that are at rest, which have no edges of their own. */
  .tab + .tab::before {
    position: absolute;
    left: -2px;
    width: 1px;
    height: 14px;
    background: var(--line);
    content: "";
    pointer-events: none;
  }

  .selected::before,
  .tab:hover::before,
  .tab:has(> .name:focus-visible)::before,
  .selected + .tab::before,
  .tab:hover + .tab::before,
  .tab:has(> .name:focus-visible) + .tab::before {
    visibility: hidden;
  }

  .tab:hover {
    background: var(--hover);
    color: var(--ink);
  }

  .selected,
  .selected:hover {
    background: var(--selected);
    color: var(--ink);
  }

  /* As a chosen row is. With several panes, only in the one in use. */
  .selected.in-use,
  .selected.in-use:hover {
    color: var(--accent);
  }

  .preview .title {
    font-style: italic;
  }

  .dragged {
    opacity: 0.5;
  }

  .tab.drop-before::before,
  .drop-after::after {
    visibility: visible;
    position: absolute;
    top: 4px;
    bottom: 4px;
    left: -2px;
    z-index: 1;
    width: 2px;
    height: auto;
    border-radius: 1px;
    background: var(--accent);
    content: "";
    pointer-events: none;
  }

  .drop-after::after {
    right: -2px;
    left: auto;
  }

  /* Around the whole tab, and not only its name. */
  .tab:has(> .name:focus-visible) {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
  }

  .name {
    display: flex;
    flex: 1 1 auto;
    align-items: baseline;
    min-width: 0;
    height: 100%;
    padding: 0 12px;
    line-height: 30px;
    text-align: left;
    white-space: pre;
  }

  .name:focus-visible {
    outline: none;
  }

  .title {
    display: flex;
    flex: 0 1 auto;
    min-width: 24px;
  }

  .title > span:first-child,
  .folder {
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .title > span:first-child {
    flex: 0 1000 auto;
    min-width: min(4ch, 100%);
  }

  .end {
    flex: 0 1 auto;
    overflow: hidden;
  }

  .folder {
    flex: none;
    max-width: 45%;
    margin-left: 6px;
    color: var(--muted);
    font-size: 12px;
    font-weight: 400;
  }

  /* For the close button, which the name can use until that shows. */
  .room {
    flex: 0 1000 auto;
    width: 18px;
  }

  .tab:not(.long) .room,
  .selected .room,
  .tab:hover .room,
  .tab:focus-within .room {
    flex-shrink: 0;
  }

  .unsaved {
    flex: none;
    width: 7px;
    height: 7px;
    margin-right: 6px;
    border-radius: 50%;
    background: var(--danger);
    translate: 0 -1px;
  }

  /* Like the line beside what an agent wrote. */
  .changed {
    flex: none;
    align-self: center;
    width: 3px;
    height: 13px;
    margin-right: 7px;
    border-radius: 2px;
    background: var(--agent-mark);
  }

  .close {
    position: absolute;
    right: 3px;
    width: 24px;
    height: 24px;
    border-radius: 7px;
  }

  .close:hover {
    background: color-mix(in oklab, var(--ink) 10%, transparent);
  }

  @media (hover: hover) {
    .tab:not(.selected, :hover, :focus-within) .close {
      opacity: 0;
    }
  }

  /* No room for it beside the name. */
  @container pane-bar (max-width: 180px) {
    .tab:not(:hover, :focus-within) .close {
      opacity: 0;
    }

    .long:not(:hover, :focus-within) .room {
      flex-shrink: 1000;
    }
  }

  .hidden {
    display: flex;
    flex: none;
    align-items: center;
    gap: 2px;
    height: 26px;
    padding: 0 5px 0 8px;
    border-radius: var(--radius);
    color: var(--muted);
    font-size: 12px;
    font-variant-numeric: tabular-nums;
  }

  .hidden:hover {
    background: var(--hover);
    color: var(--ink);
  }

  .hidden .unsaved {
    margin-right: 3px;
    translate: none;
  }

  /* Where backgrounds are not drawn. */
  @media (forced-colors: active) {
    .selected,
    .selected:hover,
    .selected.in-use {
      forced-color-adjust: none;
      background: Highlight;
      color: HighlightText;
    }

    .selected .folder,
    .selected .close {
      color: HighlightText;
    }

    .unsaved,
    .changed,
    .drop-before::before,
    .drop-after::after {
      forced-color-adjust: none;
      background: CanvasText;
    }

    .selected .unsaved,
    .selected .changed {
      background: HighlightText;
    }
  }
</style>
