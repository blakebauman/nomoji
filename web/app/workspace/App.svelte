<script lang="ts">
  import Explorer from "../features/explorer/Explorer.svelte";
  import { title } from "./paths";
  import Tabs from "./Tabs.svelte";
  import Welcome from "./Welcome.svelte";
  import { Workspace } from "./workspace.svelte";

  const workspace = new Workspace();
  $effect(() => workspace.start());

  let explorer = $state<Explorer>();
  const active = $derived(workspace.tabs.find((tab) => tab.path === workspace.activePath));

  const isMac = navigator.platform.startsWith("Mac");
  const modifier = isMac ? "⌘" : "Ctrl+";

  function shortcut(event: KeyboardEvent) {
    if (!workspace.vault) return;
    const key = event.key.toLowerCase();
    if (event.ctrlKey && key === "tab") {
      workspace.cycleTabs(event.shiftKey ? -1 : 1);
    } else if ((isMac ? event.metaKey : event.ctrlKey) && !event.altKey && !event.shiftKey) {
      if (key === "n") explorer?.newNote();
      else if (key === "w" && active) workspace.closeTab(active.path);
      else return;
    } else {
      return;
    }
    event.preventDefault();
  }
</script>

<svelte:window onkeydown={shortcut} />

{#if workspace.vault}
  <div class="workspace">
    <Explorer bind:this={explorer} {workspace} />
    <main>
      <Tabs {workspace} />
      {#if active}
        <div class="note" role="tabpanel" id="note" aria-label={title(active.path)} tabindex="-1">
          <pre>{active.content}</pre>
        </div>
      {:else}
        <p class="empty">Open a note from the list, or press {modifier}N to create one.</p>
      {/if}
    </main>
  </div>
{:else if workspace.ready}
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

  .note {
    flex: 1;
    overflow: auto;
    padding: 28px 32px;
  }

  pre {
    max-width: 70ch;
    margin: 0 auto;
    font: 15px / 1.6 system-ui, sans-serif;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    user-select: text;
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
