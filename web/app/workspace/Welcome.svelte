<script lang="ts">
  import type { Workspace } from "./workspace.svelte";

  const { workspace }: { workspace: Workspace } = $props();
</script>

<main>
  <h1>Open a vault</h1>
  <p>
    A vault is any folder of Markdown files. NOMOJI keeps its history of changes in a hidden
    <code>.nomoji</code> folder inside it.
  </p>
  <button onclick={() => workspace.pickVault()}>Choose folder</button>
</main>

<style>
  main {
    display: flex;
    flex-direction: column;
    align-items: start;
    justify-content: center;
    gap: 12px;
    max-width: 400px;
    height: 100%;
    margin: 0 auto;
    padding: 24px;
  }

  h1 {
    margin: 0;
    font-size: 20px;
    font-weight: 600;
  }

  p {
    margin: 0;
    color: var(--muted);
    text-wrap: pretty;
  }

  code {
    color: var(--ink);
    font-family: ui-monospace, monospace;
  }

  button {
    margin-top: 8px;
    padding: 7px 14px;
    border-radius: var(--radius);
    background: var(--accent);
    color: var(--on-accent);
    font-weight: 500;
  }

  button:hover,
  button:active {
    background: var(--accent-hover);
  }

  button:focus-visible {
    outline-offset: 2px;
  }
</style>
