<script lang="ts">
  import { commands, type SearchResults } from "@nomoji/ipc";
  import { tick } from "svelte";
  import type { Workspace } from "../../workspace/workspace.svelte";
  import Mentions from "../mentions/Mentions.svelte";

  const { workspace }: { workspace: Workspace } = $props();
  let input: HTMLInputElement;
  let mentions = $state<Mentions>();
  let query = $state("");
  let results = $state.raw<SearchResults | null>(null);
  let error = $state<string | null>(null);

  $effect(() => {
    // Search again when notes change.
    workspace.indexVersion;
    const wanted = query.trim();
    if (!wanted) {
      results = error = null;
      return;
    }
    let current = true;
    commands.search(wanted).then((result) => {
      // A later search may have finished first.
      if (!current) return;
      error = result.status === "error" ? result.error.message : null;
      if (result.status === "ok") results = result.data;
    });
    return () => {
      current = false;
    };
  });

  /** Takes the keyboard, searching for `text` if given. */
  export async function show(text?: string) {
    if (text !== undefined) query = text;
    await tick();
    input.focus();
    input.select();
  }
</script>

<div class="search">
  <input
    bind:this={input}
    bind:value={query}
    type="search"
    aria-label="Search notes"
    placeholder="Search notes"
    autocomplete="off"
    spellcheck="false"
    onkeydown={(event) => {
      if (event.key !== "ArrowDown" || event.isComposing) return;
      event.preventDefault();
      mentions?.focus();
    }}
  />
  <p role="status">
    {#if error}
      Couldn't search: {error}
    {:else if results}
      {results.total === 0 ? "No notes match." : results.total === 1 ? "1 note" : `${results.total} notes`}{results.total > results.notes.length ? `, showing the best ${results.notes.length}` : ""}
    {:else if query.trim()}
      Searching…
    {/if}
  </p>
  <div class="results">
    {#if results}
      <Mentions bind:this={mentions} {workspace} notes={results.notes} />
    {:else if !query.trim()}
      <dl>
        <dt>"exact words"</dt>
        <dd>words in this order</dd>
        <dt>-word</dt>
        <dd>without this word</dd>
        <dt>tag:name</dt>
        <dd>notes with a tag</dd>
        <dt>path:folder</dt>
        <dd>part of the path</dd>
        <dt>file:name</dt>
        <dd>part of the file name</dd>
      </dl>
    {/if}
  </div>
</div>

<style>
  .search {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
    padding: 6px 6px 0;
  }

  input {
    flex: none;
    width: 100%;
    padding: 6px 12px;
    border: 1px solid var(--edge);
    border-radius: var(--radius-control);
    background: var(--field);
  }

  input::placeholder {
    color: var(--muted);
  }

  p {
    flex: none;
    margin: 0;
    padding: 6px 8px;
    color: var(--muted);
  }

  .results {
    flex: 1;
    padding-bottom: 24px;
    overflow-y: auto;
  }

  dl {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 4px 12px;
    margin: 0;
    padding: 0 8px;
    color: var(--muted);
  }

  dt {
    color: var(--ink);
  }

  dd {
    margin: 0;
  }
</style>
