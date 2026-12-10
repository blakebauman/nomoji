<script lang="ts">
  import { flushSync, tick } from "svelte";
  import { parent, title } from "../../workspace/paths";
  import type { Workspace } from "../../workspace/workspace.svelte";
  import { search } from "./search";

  const LIMIT = 50;

  const { workspace }: { workspace: Workspace } = $props();
  let dialog: HTMLDialogElement;
  let list = $state<HTMLElement>();
  let open = $state(false);
  let query = $state("");
  let selected = $state(0);

  /** Every file, with open notes first. */
  const paths = $derived.by(() => {
    if (!open) return [];
    const tabs = workspace.tabs.map((tab) => tab.path);
    const opened = new Set(tabs);
    const files = workspace.entries.filter((entry) => !entry.folder && !opened.has(entry.path));
    return [...tabs, ...files.map((entry) => entry.path)];
  });
  const results = $derived(search(paths, query, LIMIT));

  export function show() {
    // The input must be there for the dialog to focus it.
    flushSync(() => {
      query = "";
      selected = 0;
      open = true;
    });
    dialog.showModal();
  }

  export function isOpen() {
    return open;
  }

  async function choose(path: string | undefined) {
    if (path === undefined) return;
    dialog.close();
    await workspace.openNote(path);
    await workspace.focusEditor();
  }

  async function keydown(event: KeyboardEvent) {
    if (event.isComposing) return;
    const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
    if (event.key === "Enter") {
      choose(results[selected]);
    } else if (step && results.length) {
      selected = (selected + step + results.length) % results.length;
      await tick();
      list?.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: "nearest" });
    } else if (!step) {
      return;
    }
    event.preventDefault();
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<dialog
  bind:this={dialog}
  aria-label="Go to note"
  onclose={() => (open = false)}
  onpointerdown={(event) => event.target === dialog && dialog.close()}
>
  {#if open}
    <div class="content">
      <input
        type="text"
        role="combobox"
        aria-label="Find a note"
        aria-expanded="true"
        aria-controls="switcher-results"
        aria-activedescendant={results.length ? `switcher-${selected}` : undefined}
        placeholder="Find a note"
        autocomplete="off"
        spellcheck="false"
        bind:value={query}
        oninput={() => (selected = 0)}
        onkeydown={keydown}
      />
      <ul id="switcher-results" role="listbox" aria-label="Notes" bind:this={list}>
        {#each results as path, index (path)}
          <li
            id="switcher-{index}"
            role="option"
            aria-selected={index === selected}
            aria-label={path}
            onpointermove={() => (selected = index)}
            onclick={() => choose(path)}
            onkeydown={() => {}}
          >
            <span>{title(path)}</span>
            <span class="folder">{parent(path)}</span>
          </li>
        {/each}
      </ul>
      {#if !results.length}
        <p role="status">No notes match.</p>
      {/if}
    </div>
  {/if}
</dialog>

<style>
  dialog {
    width: min(520px, calc(100vw - 32px));
    margin: 12vh auto auto;
    padding: 0;
    overflow: hidden;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--bg);
    color: var(--ink);
    box-shadow: 0 8px 30px oklch(0 0 0 / 0.18);
  }

  dialog::backdrop {
    background: oklch(0 0 0 / 0.15);
  }

  input {
    width: 100%;
    padding: 12px 14px;
    border: 0;
    outline: 0;
    background: none;
    font-size: 15px;
  }

  input::placeholder {
    color: var(--muted);
  }

  ul {
    max-height: min(400px, 60vh);
    margin: 0;
    padding: 6px;
    overflow-y: auto;
    border-top: 1px solid var(--line);
    list-style: none;
  }

  ul:empty {
    display: none;
  }

  li {
    display: flex;
    align-items: baseline;
    gap: 10px;
    padding: 5px 8px;
    border-radius: var(--radius);
  }

  [aria-selected="true"] {
    background: var(--selected);
  }

  span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .folder {
    flex: 1 1000 auto;
    min-width: 0;
    color: var(--muted);
    text-align: right;
  }

  p {
    margin: 0;
    padding: 4px 14px 14px;
    color: var(--muted);
  }
</style>
