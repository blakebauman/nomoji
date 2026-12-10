<script lang="ts">
  import Explorer from "../features/explorer/Explorer.svelte";
  import QuickSwitcher from "../features/quick-switcher/QuickSwitcher.svelte";
  import Editor from "./Editor.svelte";
  import Tabs from "./Tabs.svelte";
  import Welcome from "./Welcome.svelte";
  import { Workspace } from "./workspace.svelte";

  const workspace = new Workspace();
  $effect(() => workspace.start());

  let explorer = $state<Explorer>();
  let switcher = $state<QuickSwitcher>();

  const showing = $derived(
    workspace.vault !== null && workspace.opening === null && workspace.largeFolder === null,
  );

  const isMac = navigator.platform.startsWith("Mac");
  const modifier = isMac ? "⌘" : "Ctrl+";

  function shortcut(event: KeyboardEvent) {
    if (!showing || switcher?.isOpen()) return;
    const key = event.key.toLowerCase();
    if (event.ctrlKey && key === "tab") {
      workspace.cycleTabs(event.shiftKey ? -1 : 1);
      workspace.focusEditor();
    } else if ((isMac ? event.metaKey : event.ctrlKey) && !event.altKey && !event.shiftKey) {
      if (key === "n") explorer?.newNote();
      else if (key === "p") switcher?.show();
      else if (key === "w" && workspace.active) {
        workspace.closeTab(workspace.active.path).then(() => workspace.focusEditor());
      }
      else return;
    } else {
      return;
    }
    event.preventDefault();
  }
</script>

<svelte:window onkeydown={shortcut} onblur={() => workspace.saveAll()} />

{#if showing}
  <div class="workspace">
    <Explorer bind:this={explorer} {workspace} />
    <main>
      <Tabs {workspace} />
      {#each workspace.tabs as buffer (buffer)}
        <Editor {workspace} {buffer} />
      {:else}
        <p class="empty">Open a note from the list, or press {modifier}P to find one or {modifier}N to create one.</p>
      {/each}
    </main>
  </div>
  <QuickSwitcher bind:this={switcher} {workspace} />
{:else if workspace.ready || workspace.opening}
  <Welcome {workspace} />
{/if}

{#if workspace.error}
  <div class="notice" role="alert">
    <span>{workspace.error}</span>
    <button class="icon-button" aria-label="Dismiss" onclick={() => (workspace.error = null)}>
      <svg viewBox="0 0 16 16" width="12" height="12" aria-hidden="true">
        <path d="M3 3l10 10M13 3L3 13" stroke="currentColor" stroke-width="1.5" />
      </svg>
    </button>
  </div>
{/if}

<style>
  .workspace {
    display: grid;
    grid-template-columns: clamp(180px, 24vw, 260px) minmax(0, 1fr);
    height: 100%;
  }

  main {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }

  .empty {
    margin: auto;
    padding: 24px;
    color: var(--muted);
    text-align: center;
  }

  .notice {
    position: fixed;
    right: 16px;
    bottom: 16px;
    z-index: var(--layer-notice);
    display: flex;
    align-items: start;
    gap: 8px;
    max-width: min(420px, calc(100vw - 32px));
    padding: 8px 8px 8px 12px;
    border: 1px solid var(--danger);
    border-radius: var(--radius);
    background: var(--bg);
  }

  .notice span {
    padding: 4px 0;
    overflow-wrap: anywhere;
  }
</style>
