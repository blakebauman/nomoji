<script lang="ts">
  import ChevronRight from "@lucide/svelte/icons/chevron-right";
  import FileText from "@lucide/svelte/icons/file-text";
  import { title } from "../../workspace/paths";
  import type { Workspace } from "../../workspace/workspace.svelte";

  /** The notes that are open, in any pane. */
  const { workspace }: { workspace: Workspace } = $props();

  async function show(path: string) {
    await workspace.openNote(path);
    await workspace.focusEditor();
  }
</script>

{#if workspace.tabs.length}
  <details open>
    <summary><ChevronRight size={14} /> Open notes</summary>
    <ul>
      {#each workspace.tabs as tab (tab.id)}
        <li>
          <button
            class:current={tab.path === workspace.activePath}
            title={tab.path}
            onclick={() => show(tab.path)}
            onauxclick={(event) => {
              if (event.button === 1) workspace.closeTab(tab.path);
            }}
          >
            <FileText size={15} /><span>{title(tab.path)}</span>
          </button>
        </li>
      {/each}
    </ul>
  </details>
{/if}

<style>
  details {
    flex: none;
    margin-bottom: 6px;
  }

  summary {
    display: flex;
    align-items: center;
    gap: 5px;
    height: 30px;
    padding: 0 15px 0 12px;
    color: var(--muted);
    cursor: default;
    list-style: none;
  }

  summary::-webkit-details-marker {
    display: none;
  }

  details[open] > summary > :global(svg) {
    transform: rotate(90deg);
  }

  ul {
    max-height: 150px;
    margin: 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
  }

  button {
    display: flex;
    align-items: center;
    gap: 7px;
    width: 100%;
    height: 30px;
    padding: 0 15px 0 31px;
    text-align: left;
  }

  button > :global(svg) {
    flex: none;
    color: var(--muted);
  }

  button:hover {
    background: var(--hover);
  }

  .current,
  .current > :global(svg) {
    color: var(--accent);
  }

  span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
