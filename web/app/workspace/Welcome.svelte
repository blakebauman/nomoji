<script lang="ts">
  import type { Workspace } from "./workspace.svelte";

  const { workspace }: { workspace: Workspace } = $props();

  // A path on this computer, which on Windows is separated by `\`.
  const path = $derived(workspace.opening?.path ?? workspace.largeFolder ?? "");
  const folder = $derived(path.split(/[\\/]/).findLast(Boolean) ?? path);
  const progress = $derived(workspace.opening?.progress);
  const number = new Intl.NumberFormat();
</script>

<main>
  {#if workspace.opening}
    <h1>Opening {folder}</h1>
    <progress aria-label="Opening {folder}" value={progress?.done} max={progress?.total ?? undefined}
    ></progress>
    <p>
      {#if !progress}
        Looking through the folder…
      {:else if progress.total === null}
        {number.format(progress.done)} files and folders found
      {:else}
        {number.format(progress.done)} of {number.format(progress.total ?? 0)} files checked
      {/if}
    </p>
    <button class="quiet" onclick={() => workspace.cancelOpen()}>Cancel</button>
  {:else if workspace.largeFolder !== null}
    {@const large = workspace.largeFolder}
    <h1>{folder} has a lot of files</h1>
    <p>
      NOMOJI reads every file in a vault that is stored on this computer, so opening this folder
      could take a while. A folder with only your notes works best.
    </p>
    <div class="actions">
      <button onclick={() => workspace.pickVault()}>Choose another folder</button>
      <button class="quiet" onclick={() => workspace.openVault(large, true)}>Open anyway</button>
      {#if workspace.vault}
        <button class="quiet" onclick={() => (workspace.largeFolder = null)}>Cancel</button>
      {/if}
    </div>
  {:else}
    <h1>Open a vault</h1>
    <p>
      A vault is any folder of Markdown files. NOMOJI keeps its history of changes in a hidden
      <code>.nomoji</code> folder inside it.
    </p>
    <button onclick={() => workspace.pickVault()}>Choose folder</button>
    {#if workspace.recentVaults.length}
      <section aria-labelledby="recent">
        <h2 id="recent">Recent</h2>
        <ul>
          {#each workspace.recentVaults as vault (vault.path)}
            <li>
              <button class="recent" onclick={() => workspace.openVault(vault.path, false)}>
                <span>{vault.name}</span>
                <span class="path">{vault.path}</span>
              </button>
            </li>
          {/each}
        </ul>
      </section>
    {/if}
  {/if}
</main>

<style>
  main {
    display: flex;
    flex-direction: column;
    align-items: start;
    justify-content: safe center;
    gap: 12px;
    max-width: 400px;
    height: 100%;
    margin: 0 auto;
    padding: 24px;
    overflow-y: auto;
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
    padding: 8px 16px;
    border-radius: var(--radius-control);
    background: var(--primary);
    color: var(--on-primary);
    font-weight: 500;
  }

  button:hover,
  button:active {
    background: var(--primary-hover);
  }

  section {
    width: 100%;
    margin-top: 20px;
  }

  h2 {
    margin: 0 0 4px;
    color: var(--muted);
    font-size: 13px;
    font-weight: 500;
  }

  ul {
    margin: 0 -10px;
    padding: 0;
    list-style: none;
  }

  .recent {
    display: grid;
    width: 100%;
    margin: 0;
    padding: 6px 10px;
    border-radius: var(--radius);
    background: none;
    color: var(--ink);
    font-weight: 400;
    text-align: left;
  }

  .recent:hover,
  .recent:active {
    background: var(--hover);
  }

  .recent span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .path {
    color: var(--muted);
  }

  .actions {
    display: flex;
    gap: 8px;
  }

  .quiet {
    border: 1px solid var(--line);
    background: none;
    color: var(--ink);
  }

  .quiet:hover,
  .quiet:active {
    background: var(--hover);
  }

  progress {
    width: 100%;
    accent-color: var(--primary);
  }

  button:focus-visible {
    outline-offset: 2px;
  }
</style>
