<script lang="ts">
  import type { Mentions } from "@nomoji/ipc";
  import { parent, title } from "../../workspace/paths";
  import type { Workspace } from "../../workspace/workspace.svelte";

  /** Notes, and the lines in each that matched. */
  const { workspace, notes }: { workspace: Workspace; notes: Mentions[] } = $props();
  let list: HTMLElement;

  async function open(path: string, line?: number) {
    await workspace.openNote(path);
    if (workspace.activePath === path) await workspace.focusEditor(line);
  }

  function keydown(event: KeyboardEvent) {
    const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
    if (!step) return;
    const buttons = [...list.querySelectorAll("button")];
    const next = buttons[buttons.findIndex((button) => button === document.activeElement) + step];
    if (!next) return;
    event.preventDefault();
    next.focus();
  }

  export function focus() {
    list.querySelector("button")?.focus();
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<ul bind:this={list} onkeydown={keydown}>
  {#each notes as note (note.path)}
    <li>
      <button class="note" title={note.path} onclick={() => open(note.path)}>
        <span>{title(note.path)}</span>
        <span class="folder">{parent(note.path)}</span>
      </button>
      {#each note.excerpts as excerpt (excerpt.line)}
        <button class="excerpt" onclick={() => open(note.path, excerpt.line)}>
          {#each excerpt.parts as part}{#if part.matched}<mark>{part.text}</mark>{:else}{part.text}{/if}{/each}
        </button>
      {/each}
    </li>
  {/each}
</ul>

<style>
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    padding-bottom: 6px;
  }

  button {
    display: block;
    width: 100%;
    padding: 4px 8px;
    border-radius: var(--radius);
    text-align: left;
  }

  button:hover {
    background: var(--hover);
  }

  .note {
    display: flex;
    gap: 8px;
    align-items: baseline;
    font-weight: 600;
  }

  .note span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .folder {
    flex: 1 1000 auto;
    min-width: 0;
    color: var(--muted);
    font-weight: 400;
    text-align: right;
  }

  .excerpt {
    padding-left: 16px;
    color: var(--muted);
    overflow-wrap: anywhere;
  }

  mark {
    border-radius: 2px;
    background: var(--selected);
    color: var(--ink);
  }
</style>
