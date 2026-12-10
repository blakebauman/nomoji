<script lang="ts">
  import type { Workspace } from "../../workspace/workspace.svelte";

  const { workspace }: { workspace: Workspace } = $props();
  let menu: HTMLElement;
  let button: HTMLButtonElement;

  function open() {
    const { left, bottom } = button.getBoundingClientRect();
    menu.style.left = `${left}px`;
    menu.style.top = `${bottom + 2}px`;
    menu.showPopover();
    menu.querySelector("button")?.focus();
  }

  function choose(action: () => void) {
    menu.hidePopover();
    action();
  }

  function key(event: KeyboardEvent) {
    const items = [...menu.querySelectorAll("button")];
    const index = items.findIndex((item) => item === document.activeElement);
    const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
    if (step) items[(index + step + items.length) % items.length]?.focus();
    else if (event.key === "Home") items[0]?.focus();
    else if (event.key === "End") items.at(-1)?.focus();
    else if (event.key === "Tab") menu.hidePopover();
    else return;
    event.preventDefault();
  }
</script>

<button
  class="vault"
  title={workspace.vault?.path}
  aria-label="Vault: {workspace.vault?.name}"
  aria-haspopup="menu"
  bind:this={button}
  onclick={open}
>
  <span>{workspace.vault?.name}</span>
  <svg viewBox="0 0 16 16" width="10" height="10" fill="none" stroke="currentColor" stroke-width="1.8" aria-hidden="true">
    <path d="M3 6l5 5 5-5" />
  </svg>
</button>

<div class="menu" role="menu" tabindex="-1" popover="auto" bind:this={menu} onkeydown={key}>
  {#each workspace.recentVaults as vault (vault.path)}
    <button
      role="menuitem"
      tabindex="-1"
      title={vault.path}
      onclick={() => choose(() => workspace.openVault(vault.path, false))}
    >
      {vault.name}
    </button>
  {/each}
  {#if workspace.recentVaults.length > 0}<hr />{/if}
  <button role="menuitem" tabindex="-1" onclick={() => choose(() => workspace.pickVault())}>
    Open another folder…
  </button>
  <button role="menuitem" tabindex="-1" onclick={() => choose(() => workspace.closeVault())}>
    Close vault
  </button>
</div>

<style>
  .vault {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    height: 26px;
    margin-right: auto;
    padding: 0 8px;
    border-radius: var(--radius);
    font-weight: 600;
  }

  .vault:hover {
    background: var(--hover);
  }

  span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  svg {
    flex: none;
    color: var(--muted);
  }

  .menu {
    position: fixed;
    inset: auto;
    z-index: var(--layer-menu);
    min-width: 180px;
    max-width: 320px;
    margin: 0;
    padding: 4px;
    border: 1px solid var(--line);
    border-radius: 7px;
    background: var(--bg);
    color: var(--ink);
    box-shadow: 0 6px 20px oklch(0 0 0 / 0.16);
  }

  .menu button {
    display: block;
    width: 100%;
    padding: 5px 10px;
    overflow: hidden;
    border-radius: 4px;
    text-align: left;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .menu button:hover,
  .menu button:focus-visible {
    outline: none;
    background: var(--hover);
  }

  hr {
    margin: 4px 0;
    border: 0;
    border-top: 1px solid var(--line);
  }
</style>
