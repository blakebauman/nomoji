<script lang="ts">
  import ChevronRight from "@lucide/svelte/icons/chevron-right";
  import FileIcon from "@lucide/svelte/icons/file";
  import FilePlus from "@lucide/svelte/icons/file-plus";
  import FileText from "@lucide/svelte/icons/file-text";
  import Folder from "@lucide/svelte/icons/folder";
  import FolderOpen from "@lucide/svelte/icons/folder-open";
  import FolderPlus from "@lucide/svelte/icons/folder-plus";
  import OpenNotes from "./OpenNotes.svelte";
  import VaultMenu from "./VaultMenu.svelte";
  import { tick } from "svelte";
  import { SvelteSet } from "svelte/reactivity";
  import {
    basename,
    hiddenExtension,
    join,
    parent,
    rebase,
    title,
    within,
  } from "../../workspace/paths";
  import type { Workspace } from "../../workspace/workspace.svelte";
  import { groupByFolder, type Row, typeAhead, visibleRows } from "./tree";

  const { workspace }: { workspace: Workspace } = $props();

  const isMac = navigator.platform.startsWith("Mac");
  const expanded = new SvelteSet<string>();
  let tree = $state<HTMLElement>();
  let menu = $state<HTMLElement>();
  /** The last row the user was on, by path. */
  let current = $state<string | null>(null);
  let renaming = $state<string | null>(null);
  /** The new note being named, which takes the keyboard afterwards. */
  let naming: string | null = null;
  let cut = $state<string | null>(null);
  let dragging = $state<string | null>(null);
  /** The folder a drop would go into. `""` is the vault. */
  let dropFolder = $state<string | null>(null);
  let menuRow = $state.raw<Row | null>(null);

  const children = $derived(groupByFolder(workspace.entries));
  const rows = $derived(visibleRows(children, (path) => expanded.has(path)));
  const index = $derived(rows.findIndex((row) => row.path === current));
  const tabStop = $derived(rows[Math.max(0, index)]?.path);

  // Show the active note in the tree.
  $effect(() => {
    if (workspace.activePath === null) return;
    current = workspace.activePath;
    expandAbove(workspace.activePath);
  });

  function expandAbove(path: string) {
    for (let folder = parent(path); folder; folder = parent(folder)) expanded.add(folder);
  }

  async function focus(path: string | undefined) {
    if (path === undefined) return;
    current = path;
    await tick();
    tree?.querySelector<HTMLElement>(`[data-path="${CSS.escape(path)}"]`)?.focus();
  }

  /** The folder that new entries go into. */
  function targetFolder(): string {
    const row = rows[index];
    if (!row) return "";
    return row.folder ? row.path : parent(row.path);
  }

  export async function newNote() {
    const path = await workspace.createNote(targetFolder());
    naming = path ?? null;
    startRenaming(path);
  }

  export async function newFolder() {
    startRenaming(await workspace.createFolder(targetFolder()));
  }

  export function focusTree() {
    focus(tabStop);
  }

  export function startRenaming(path: string | undefined) {
    if (path === undefined) return;
    expandAbove(path);
    current = path;
    renaming = path;
  }

  /** `refocus` is false when the user has already moved on to something else. */
  async function finishRenaming(path: string, name: string | null, refocus = true) {
    // Removing the input blurs it, which would finish a second time.
    if (renaming !== path) return;
    renaming = null;
    const isNew = naming === path;
    naming = null;
    const trimmed = name?.trim();
    let to = path;
    if (trimmed?.includes("/")) workspace.error = "A name can't contain a slash.";
    else if (trimmed) to = join(parent(path), trimmed + hiddenExtension(path));
    if (to !== path) await move(path, to, refocus);
    else if (refocus) await focus(path);
    if (isNew && refocus) await workspace.focusEditor();
  }

  async function move(from: string, to: string, refocus = true) {
    if (from === to) return;
    const moved = await workspace.move(from, to);
    if (moved) {
      for (const path of [...expanded].filter((path) => within(from, path))) {
        expanded.delete(path);
        expanded.add(rebase(path, from, to));
      }
      expandAbove(to);
    }
    if (refocus) await focus(moved ? to : from);
  }

  function moveInto(path: string, folder: string) {
    return move(path, join(folder, basename(path)));
  }

  async function trash(path: string) {
    const at = rows.findIndex((row) => row.path === path);
    if (await workspace.trash(path)) await focus(rows[Math.min(at, rows.length - 1)]?.path);
  }

  async function openNote(path: string) {
    await workspace.openNote(path);
    // The user may be writing somewhere else by now, such as a new name for the note.
    if (!(document.activeElement instanceof HTMLInputElement)) await workspace.focusEditor();
  }

  function activate(row: Row) {
    current = row.path;
    if (!row.folder) openNote(row.path);
    else if (!expanded.delete(row.path)) expanded.add(row.path);
  }

  function treeKey(event: KeyboardEvent) {
    const row = rows[index] ?? rows[0];
    if (!row || event.target instanceof HTMLInputElement) return;
    const at = Math.max(0, index);
    const command = isMac ? event.metaKey : event.ctrlKey;
    const key = event.key;
    if (command && key === "x") cut = row.path;
    else if (command && key === "v" && cut !== null) {
      moveInto(cut, targetFolder());
      cut = null;
    } else if (key === "Delete" || (command && key === "Backspace")) trash(row.path);
    else if (command || event.altKey || event.ctrlKey) return;
    else if (key === "ArrowDown") focus(rows[at + 1]?.path);
    else if (key === "ArrowUp") focus(rows[at - 1]?.path);
    else if (key === "Home") focus(rows[0]?.path);
    else if (key === "End") focus(rows.at(-1)?.path);
    else if (key === "ArrowRight") {
      if (row.folder && !expanded.has(row.path)) expanded.add(row.path);
      else if (row.folder) focus(children.get(row.path)?.[0]?.path);
    } else if (key === "ArrowLeft") {
      if (row.folder && expanded.has(row.path)) expanded.delete(row.path);
      else if (row.level > 1) focus(parent(row.path));
    } else if (key === "Enter" || key === " ") activate(row);
    else if (key === "F2") startRenaming(row.path);
    else if (key === "Escape") cut = null;
    else if (key === "ContextMenu" || (event.shiftKey && key === "F10")) {
      const box = (event.target as HTMLElement).getBoundingClientRect();
      openMenu(row, box.left + 24, box.bottom);
    } else if (key.length === 1) focus(typeAhead(rows, at, key)?.path);
    else return;
    event.preventDefault();
  }

  async function openMenu(row: Row, x: number, y: number) {
    current = row.path;
    menuRow = row;
    await tick();
    if (!menu) return;
    menu.showPopover();
    menu.style.left = `${Math.min(x, innerWidth - menu.offsetWidth - 8)}px`;
    menu.style.top = `${Math.min(y, innerHeight - menu.offsetHeight - 8)}px`;
    menu.querySelector("button")?.focus();
  }

  /** Puts the keyboard back on the row that the menu was for. */
  function closeMenu() {
    menu?.hidePopover();
    const path = menuRow?.path;
    if (path === undefined) return;
    tree?.querySelector<HTMLElement>(`[data-path="${CSS.escape(path)}"]`)?.focus();
  }

  function pressOutside(event: PointerEvent) {
    if (event.target instanceof Node && menu?.contains(event.target)) return;
    menu?.hidePopover();
  }

  function menuKey(event: KeyboardEvent) {
    if (event.key === "Escape" || event.key === "Tab") {
      event.preventDefault();
      event.stopPropagation();
      closeMenu();
      return;
    }
    const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
    if (!step || !menu) return;
    event.preventDefault();
    const items = [...menu.querySelectorAll("button")];
    const at = items.findIndex((item) => item === document.activeElement);
    items[(at + step + items.length) % items.length]?.focus();
  }

  function choose(action: (path: string) => unknown) {
    const path = menuRow?.path;
    closeMenu();
    if (path !== undefined) action(path);
  }

  /** Shows where a drop would land, unless it would change nothing. */
  function dragOver(event: DragEvent, folder: string) {
    event.stopPropagation();
    const allowed = dragging !== null && !within(dragging, folder) && parent(dragging) !== folder;
    dropFolder = allowed ? folder : null;
    if (allowed) event.preventDefault();
  }

  function drop(event: DragEvent) {
    event.preventDefault();
    event.stopPropagation();
    if (dragging !== null && dropFolder !== null) moveInto(dragging, dropFolder);
    dragging = dropFolder = null;
  }

  function selectName(input: HTMLInputElement) {
    input.focus();
    input.select();
  }
</script>

<svelte:window onpointerdown={pressOutside} onblur={() => menu?.hidePopover()} />

<nav aria-label="Files">
  <header>
    <VaultMenu {workspace} />
    <button class="icon-button" title="New note" aria-label="New note" onclick={newNote}>
      <FilePlus size={16} />
    </button>
    <button class="icon-button" title="New folder" aria-label="New folder" onclick={newFolder}>
      <FolderPlus size={16} />
    </button>
  </header>

  <OpenNotes {workspace} />
  <ul
    role="tree"
    aria-label={workspace.vault?.name}
    class:drop={dropFolder === ""}
    bind:this={tree}
    onkeydown={treeKey}
    ondragover={(event) => dragOver(event, "")}
    ondragleave={() => (dropFolder = null)}
    ondrop={drop}
  >
    {#each rows as row (row.path)}
      {@const open = row.folder && expanded.has(row.path)}
      <li
        role="treeitem"
        data-path={row.path}
        aria-level={row.level}
        aria-expanded={row.folder ? open : undefined}
        aria-selected={row.path === workspace.activePath}
        tabindex={row.path === tabStop ? 0 : -1}
        class:cut={row.path === cut}
        class:drop={dropFolder === row.path}
        style:--level={row.level}
        draggable={renaming !== row.path}
        onclick={() => renaming !== row.path && activate(row)}
        onkeydown={() => {}}
        onfocus={() => (current = row.path)}
        oncontextmenu={(event) => {
          event.preventDefault();
          openMenu(row, event.clientX, event.clientY);
        }}
        ondragstart={(event) => {
          dragging = row.path;
          event.dataTransfer?.setData("text/plain", row.path);
        }}
        ondragend={() => (dragging = dropFolder = null)}
        ondragover={(event) => dragOver(event, row.folder ? row.path : parent(row.path))}
      >
        <div class="chevron" class:open>
          {#if row.folder}<ChevronRight size={14} />{/if}
        </div>
        <div class="kind">
          {#if row.folder && open}<FolderOpen size={15} />
          {:else if row.folder}<Folder size={15} />
          {:else if row.path.endsWith(".md")}<FileText size={15} />
          {:else}<FileIcon size={15} />{/if}
        </div>
        {#if renaming === row.path}
          <input
            aria-label="New name for {title(row.path)}"
            value={title(row.path)}
            spellcheck="false"
            use:selectName
            onblur={(event) => finishRenaming(row.path, event.currentTarget.value, false)}
            onkeydown={(event) => {
              if (event.isComposing) return;
              if (event.key === "Enter") finishRenaming(row.path, event.currentTarget.value);
              else if (event.key === "Escape") finishRenaming(row.path, null);
            }}
          />
        {:else}
          <span>{title(row.path)}</span>
        {/if}
      </li>
    {:else}
      <li class="empty" role="none">No notes yet.</li>
    {/each}
  </ul>
</nav>

<!-- Where the menu opens as the button is pressed, WebKit takes its release for a click outside, and
     would close a menu that closes by itself. -->
<div class="menu" role="menu" tabindex="-1" popover="manual" bind:this={menu} onkeydown={menuKey}>
  <button role="menuitem" onclick={() => choose(startRenaming)}>Rename</button>
  <button role="menuitem" onclick={() => choose((path) => (cut = path))}>Cut</button>
  {#if cut !== null}
    <button
      role="menuitem"
      onclick={() =>
        choose(() => {
          if (cut !== null) moveInto(cut, targetFolder());
          cut = null;
        })}>Move “{title(cut)}” here</button
    >
  {/if}
  <button role="menuitem" class="danger" onclick={() => choose(trash)}>Move to trash</button>
</div>

<style>
  nav {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
    user-select: none;
  }

  header {
    display: flex;
    align-items: center;
    flex: none;
    gap: 2px;
    height: 38px;
    padding: 0 6px 0 7px;
    border-bottom: 1px solid var(--line);
  }

  ul {
    flex: 1;
    margin: 0;
    padding: 2px 0 24px;
    overflow-y: auto;
    list-style: none;
  }

  li {
    display: flex;
    align-items: center;
    gap: 5px;
    height: 30px;
    padding-right: 15px;
    padding-left: calc(12px + (var(--level) - 1) * 14px);
    cursor: default;
  }

  [role="treeitem"]:hover {
    background: var(--hover);
  }

  [aria-selected="true"],
  [aria-selected="true"]:hover {
    background: var(--selected);
  }

  [aria-selected="true"],
  [aria-selected="true"] .kind {
    color: var(--accent);
  }

  .drop {
    box-shadow: inset 0 0 0 2px var(--accent);
  }

  .cut {
    opacity: 0.55;
  }

  .empty {
    padding-left: 15px;
    color: var(--muted);
  }

  .chevron {
    display: grid;
    flex: none;
    width: 14px;
    height: 14px;
    color: var(--muted);
  }

  .kind {
    display: grid;
    flex: none;
    margin-right: 2px;
    color: var(--muted);
  }

  .chevron.open {
    transform: rotate(90deg);
  }

  @media (prefers-reduced-motion: no-preference) {
    .chevron {
      transition: transform 120ms ease-out;
    }
  }

  span {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  input {
    flex: 1;
    min-width: 0;
    height: 22px;
    padding: 0 4px;
    border: 1px solid var(--accent);
    border-radius: 3px;
    outline: none;
    background: var(--bg);
    user-select: text;
  }

  .menu {
    position: fixed;
    inset: auto;
    z-index: var(--layer-menu);
    min-width: 160px;
    margin: 0;
    padding: 4px;
    border: 1px solid var(--line);
    border-radius: 10px;
    background: var(--popover);
    color: var(--ink);
    box-shadow: 0 6px 20px oklch(0 0 0 / 0.16);
  }

  .menu button {
    display: block;
    width: 100%;
    max-width: 260px;
    padding: 5px 10px;
    overflow: hidden;
    border-radius: 6px;
    text-align: left;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .menu button:hover,
  .menu button:focus-visible {
    outline: none;
    background: var(--hover);
  }

  .menu .danger {
    color: var(--danger);
  }
</style>
