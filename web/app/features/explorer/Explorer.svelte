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
  import Menu from "../../workspace/Menu.svelte";
  import type { Workspace } from "../../workspace/workspace.svelte";
  import { groupByFolder, type Row, typeAhead, visibleRows } from "./tree";

  const { workspace }: { workspace: Workspace } = $props();

  const isMac = navigator.platform.startsWith("Mac");
  const expanded = new SvelteSet<string>();
  let tree = $state<HTMLElement>();
  let menu: Menu;
  /** The last row the user was on, by path. */
  let current = $state<string | null>(null);
  let renaming = $state<string | null>(null);
  /** The new note being named, which takes the keyboard afterwards. */
  let naming: string | null = null;
  let cut = $state<string | null>(null);
  let dragging = $state<string | null>(null);
  /** The folder a drop would go into. `""` is the vault. */
  let dropFolder = $state<string | null>(null);

  const children = $derived(groupByFolder(workspace.entries));
  const rows = $derived(visibleRows(children, (path) => expanded.has(path)));
  const index = $derived(rows.findIndex((row) => row.path === current));
  const tabStop = $derived(rows[Math.max(0, index)]?.path);

  // Show the active note in the tree.
  $effect(() => {
    if (workspace.activePath === null) return;
    // While the keyboard is in the list, it says where it is.
    if (!tree?.contains(document.activeElement)) current = workspace.activePath;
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

  export function reveal(path: string | null) {
    if (path === null) return;
    expandAbove(path);
    return focus(path);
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

  /** With `stay`, the keyboard stays in the list. */
  async function openNote(path: string, preview: boolean, stay = false) {
    await workspace.openNote(path, preview);
    if (stay) return;
    // The user may be writing somewhere else by now, such as a new name for the note.
    if (!(document.activeElement instanceof HTMLInputElement)) await workspace.focusEditor();
  }

  /** With `preview`, a note shows only until the next one does. */
  function activate(row: Row, preview: boolean, stay = false) {
    current = row.path;
    if (!row.folder) openNote(row.path, preview, stay);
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
    } else if (key === "Enter" || key === " ") activate(row, key === " ", key === " ");
    else if (key === "F2") startRenaming(row.path);
    else if (key === "Escape") cut = null;
    else if (key === "ContextMenu" || (event.shiftKey && key === "F10")) {
      const box = (event.target as HTMLElement).getBoundingClientRect();
      openMenu(row, box.left + 24, box.bottom);
    } else if (key.length === 1) focus(typeAhead(rows, at, key)?.path);
    else return;
    event.preventDefault();
  }

  function openMenu(row: Row, x: number, y: number) {
    const { path } = row;
    const moved = cut;
    current = path;
    const items = [
      { name: "Rename", run: () => startRenaming(path) },
      { name: "Cut", run: () => (cut = path) },
      ...(moved === null
        ? []
        : [
            {
              name: `Move “${title(moved)}” here`,
              run: () => {
                moveInto(moved, targetFolder());
                cut = null;
              },
            },
          ]),
      { name: "Move to trash", danger: true, run: () => trash(path) },
    ];
    // The keyboard goes back to the row.
    menu.open(x, y, items, () =>
      tree?.querySelector<HTMLElement>(`[data-path="${CSS.escape(path)}"]`)?.focus(),
    );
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

<nav aria-label="Files">
  <header>
    <VaultMenu {workspace} />
    <button class="icon-button" title="New note" aria-label="New note" onclick={newNote}>
      <FilePlus size={16} />
    </button>
    <button class="icon-button quiet" title="New folder" aria-label="New folder" onclick={newFolder}>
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
        onclick={() => renaming !== row.path && activate(row, true)}
        ondblclick={() => renaming !== row.path && !row.folder && openNote(row.path, false)}
        onkeydown={() => {}}
        onfocus={() => (current = row.path)}
        oncontextmenu={(event) => {
          event.preventDefault();
          openMenu(row, event.clientX, event.clientY);
        }}
        ondragstart={(event) => {
          dragging = row.path;
          // Not as text, which could be dropped into a note.
          event.dataTransfer?.setData("application/x-nomoji-file", "");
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

<Menu bind:this={menu} />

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
  }

  @media (hover: hover) {
    nav:not(:hover, :focus-within) .quiet {
      opacity: 0;
    }
  }

  ul {
    flex: 1;
    margin: 0;
    padding: 2px 6px 24px;
    overflow-y: auto;
    list-style: none;
  }

  li {
    display: flex;
    align-items: center;
    gap: 5px;
    height: 30px;
    padding-right: 9px;
    padding-left: calc(6px + (var(--level) - 1) * 14px);
    border-radius: var(--radius);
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
    border-radius: 6px;
    outline: none;
    background: var(--bg);
    user-select: text;
  }
</style>
