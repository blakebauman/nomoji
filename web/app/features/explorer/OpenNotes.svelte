<script lang="ts">
  import ChevronRight from "@lucide/svelte/icons/chevron-right";
  import FileText from "@lucide/svelte/icons/file-text";
  import { title } from "../../workspace/paths";
  import type { Workspace } from "../../workspace/workspace.svelte";

  /** The notes that are open, in any pane. */
  const { workspace }: { workspace: Workspace } = $props();

  const OPEN_NOTES = "openNotes";
  /** Remembered on this computer. The tabs list them already, so not at first. */
  let shown = $state(localStorage.getItem(OPEN_NOTES) === "shown");
  $effect(() => localStorage.setItem(OPEN_NOTES, shown ? "shown" : "hidden"));

  /** As long as two clicks can be apart and be a double-click. */
  const DOUBLE_CLICK = 500;
  let listed = $state.raw<Workspace["tabs"]>([]);
  const tabs = $derived(workspace.tabs.filter((tab) => listed.includes(tab)));
  // Growing moves the files below, where the second click of two would then miss.
  $effect(() => {
    const now = [...workspace.tabs];
    const timer = setTimeout(() => (listed = now), DOUBLE_CLICK);
    return () => clearTimeout(timer);
  });

  async function show(path: string) {
    await workspace.openNote(path);
    await workspace.focusEditor();
  }
</script>

{#if tabs.length}
  <details bind:open={shown}>
    <summary><ChevronRight size={14} /> Open notes</summary>
    <ul>
      {#each tabs as tab (tab.id)}
        {@const folder = workspace.folders.get(tab.path)}
        <li>
          <button
            class:current={tab.path === workspace.activePath}
            aria-current={tab.path === workspace.activePath ? "true" : undefined}
            aria-label={[title(tab.path), folder, tab.unsaved && "not saved"].filter(Boolean).join(", ")}
            title={tab.unsaved ? `${tab.path} (not saved)` : tab.path}
            onclick={() => show(tab.path)}
            onauxclick={(event) => {
              if (event.button === 1) workspace.closeNote(tab);
            }}
          >
            <FileText size={15} /><span>{title(tab.path)}</span>{#if folder}<span class="folder">{folder}</span>{/if}{#if tab.unsaved}<i class="unsaved" aria-hidden="true"></i>{/if}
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
    padding: 0 6px;
    overflow-y: auto;
    list-style: none;
  }

  button {
    display: flex;
    align-items: center;
    gap: 7px;
    width: 100%;
    height: 30px;
    padding: 0 9px 0 25px;
    border-radius: var(--radius);
    text-align: left;
  }

  button > :global(svg) {
    flex: none;
    color: var(--muted);
  }

  button:hover {
    background: var(--hover);
  }

  .folder {
    flex: 0 4 auto;
    min-width: 20px;
    color: var(--muted);
    font-size: 12px;
  }

  .unsaved {
    flex: none;
    width: 7px;
    height: 7px;
    margin-left: auto;
    border-radius: 50%;
    background: var(--danger);
  }

  @media (forced-colors: active) {
    .unsaved {
      forced-color-adjust: none;
      background: CanvasText;
    }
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
