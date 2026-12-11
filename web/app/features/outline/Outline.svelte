<script lang="ts">
  import { type Heading, outline } from "@nomoji/editor";
  import type { Workspace } from "../../workspace/workspace.svelte";

  /** The headings of the note in use. */
  const { workspace }: { workspace: Workspace } = $props();
  /** How long typing must pause before looking again. */
  const PAUSE = 150;
  const { active } = $derived(workspace);
  let headings = $state.raw<Heading[]>([]);
  let found: unknown = null;
  const top = $derived(Math.min(...headings.map(({ level }) => level)));

  $effect(() => {
    const buffer = active;
    const text = buffer?.text ?? "";
    const look = () => {
      headings = outline(text);
    };
    if (found !== buffer) {
      found = buffer;
      look();
      return;
    }
    const timer = setTimeout(look, PAUSE);
    return () => clearTimeout(timer);
  });
</script>

{#if !active}
  <p>Open a note to see its headings.</p>
{:else if !headings.length}
  <p>No headings in this note yet.</p>
{:else}
  <ul>
    {#each headings as { level, text, line } (line)}
      <li>
        <button style:--depth={level - top} title={text} onclick={() => workspace.focusEditor(line)}>{text}</button>
      </li>
    {/each}
  </ul>
{/if}

<style>
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  button {
    width: 100%;
    height: 30px;
    padding: 0 9px 0 calc(9px + var(--depth) * 12px);
    overflow: hidden;
    border-radius: var(--radius);
    text-align: left;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  button:hover {
    background: var(--hover);
  }

  p {
    margin: 0;
    padding: 4px 9px;
    color: var(--muted);
  }
</style>
