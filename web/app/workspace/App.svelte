<script lang="ts">
  import Backlinks from "../features/backlinks/Backlinks.svelte";
  import QuickSwitcher from "../features/quick-switcher/QuickSwitcher.svelte";
  import Sidebar from "../features/sidebar/Sidebar.svelte";
  import Editor from "./Editor.svelte";
  import LinkPrompt from "./LinkPrompt.svelte";
  import Tabs from "./Tabs.svelte";
  import Welcome from "./Welcome.svelte";
  import { Workspace } from "./workspace.svelte";

  const workspace = new Workspace();
  $effect(() => workspace.start());

  let sidebar = $state<Sidebar>();
  let switcher = $state<QuickSwitcher>();
  let backlinks = $state(innerWidth >= 1000);

  const showing = $derived(
    workspace.vault !== null && workspace.opening === null && workspace.largeFolder === null,
  );

  const isMac = navigator.platform.startsWith("Mac");
  const modifier = isMac ? "⌘" : "Ctrl+";

  function shortcut(event: KeyboardEvent) {
    if (!showing || switcher?.isOpen() || workspace.linkPrompt) return;
    const key = event.key.toLowerCase();
    if (event.ctrlKey && key === "tab") {
      workspace.cycleTabs(event.shiftKey ? -1 : 1);
      workspace.focusEditor();
    } else if ((isMac ? event.metaKey : event.ctrlKey) && !event.altKey && event.shiftKey) {
      if (key === "f") sidebar?.showSearch();
      else if (key === "b") backlinks = !backlinks;
      else return;
    } else if ((isMac ? event.metaKey : event.ctrlKey) && !event.altKey) {
      if (key === "n") sidebar?.newNote();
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
  <div class="workspace" class:backlinks>
    <Sidebar bind:this={sidebar} {workspace} />
    <main>
      <header>
        <Tabs {workspace} />
        <button
          class="icon-button"
          aria-label="Backlinks"
          aria-pressed={backlinks}
          title="Backlinks ({isMac ? "⇧⌘B" : "Ctrl+Shift+B"})"
          onclick={() => (backlinks = !backlinks)}
        >
          <svg viewBox="0 0 16 16" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.3" aria-hidden="true">
            <path d="M1.5 2.5h13v11h-13zM10 2.5v11" />
          </svg>
        </button>
      </header>
      {#each workspace.tabs as buffer (buffer)}
        <Editor {workspace} {buffer} />
      {:else}
        <p class="empty">Open a note from the list, or press {modifier}P to find one or {modifier}N to create one.</p>
      {/each}
    </main>
    {#if backlinks}
      <Backlinks {workspace} />
    {/if}
  </div>
  <QuickSwitcher bind:this={switcher} {workspace} />
{:else if workspace.ready || workspace.opening}
  <Welcome {workspace} />
{/if}

{#if workspace.linkPrompt}
  <LinkPrompt prompt={workspace.linkPrompt} />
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
    grid-template-rows: minmax(0, 1fr);
    height: 100%;
  }

  .workspace.backlinks {
    grid-template-columns: clamp(180px, 24vw, 260px) minmax(0, 1fr) clamp(180px, 24vw, 280px);
  }

  header {
    display: flex;
    flex: none;
    align-items: center;
    height: 38px;
    padding-right: 6px;
    border-bottom: 1px solid var(--line);
    background: var(--panel);
  }

  header .icon-button {
    flex: none;
    margin-left: auto;
  }

  [aria-pressed="true"] {
    background: var(--selected);
    color: var(--ink);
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
