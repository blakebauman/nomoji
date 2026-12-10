<script lang="ts">
  import { commands, type TagInfo } from "@nomoji/ipc";
  import type { Workspace } from "../../workspace/workspace.svelte";

  const { workspace, onchoose }: { workspace: Workspace; onchoose: (tag: string) => void } =
    $props();
  let tags = $state.raw<TagInfo[] | null>(null);
  let error = $state<string | null>(null);

  $effect(() => {
    workspace.indexVersion;
    let current = true;
    commands.tags().then((result) => {
      if (!current) return;
      error = result.status === "error" ? result.error.message : null;
      if (result.status === "ok") tags = result.data;
    });
    return () => {
      current = false;
    };
  });
</script>

{#if error}
  <p role="status">Couldn't list tags: {error}</p>
{:else if tags?.length === 0}
  <p>No tags yet. Type #name in a note to add one.</p>
{:else if tags}
  <ul aria-label="Tags">
    {#each tags as tag (tag.name)}
      <li>
        <button onclick={() => onchoose(tag.name)}>
          <span class="name">#{tag.name}</span>
          <span class="count" aria-label={tag.count === 1 ? "1 note" : `${tag.count} notes`}>{tag.count}</span>
        </button>
      </li>
    {/each}
  </ul>
{/if}

<style>
  ul {
    flex: 1;
    margin: 0;
    padding: 6px 6px 24px;
    overflow-y: auto;
    list-style: none;
  }

  button {
    display: flex;
    gap: 8px;
    width: 100%;
    padding: 4px 8px;
    border-radius: var(--radius);
    text-align: left;
  }

  button:hover {
    background: var(--hover);
  }

  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .count,
  p {
    color: var(--muted);
  }

  p {
    margin: 0;
    padding: 12px 14px;
  }
</style>
