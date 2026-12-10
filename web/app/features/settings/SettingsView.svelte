<script lang="ts">
  import type { Workspace } from "../../workspace/workspace.svelte";

  const { workspace }: { workspace: Workspace } = $props();
  const { settings } = $derived(workspace);
  const values = $derived(settings.values);
  let heading: HTMLElement;

  const THEMES = [
    { id: "system", name: "As the computer is set" },
    { id: "light", name: "Light" },
    { id: "dark", name: "Dark" },
  ] as const;

  // It takes the place of what the user was doing.
  $effect(() => heading.focus());
  // The folder is not watched.
  $effect(() => {
    settings.loadSnippets();
  });

  function size(key: "textSize" | "lineWidth", input: HTMLInputElement) {
    if (input.checkValidity()) settings.change({ [key]: input.valueAsNumber });
    else input.value = String(values[key]);
  }

  function keydown(event: KeyboardEvent) {
    if (event.key !== "Escape") return;
    event.preventDefault();
    workspace.hideView();
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<section class="view" aria-labelledby="settings-title" onkeydown={keydown}>
  <header>
    <h2 id="settings-title" tabindex="-1" bind:this={heading}>Settings for {workspace.vault?.name}</h2>
    <button class="icon-button" aria-label="Close" title="Close (Esc)" onclick={() => workspace.hideView()}>
      <svg viewBox="0 0 16 16" width="12" height="12" aria-hidden="true">
        <path d="M3 3l10 10M13 3L3 13" stroke="currentColor" stroke-width="1.5" />
      </svg>
    </button>
  </header>
  <div class="body">
    <label>
      Theme
      <select value={values.theme} onchange={(event) => {
        const chosen = THEMES.find(({ id }) => id === event.currentTarget.value);
        if (chosen) settings.change({ theme: chosen.id });
      }}>
        {#each THEMES as { id, name } (id)}
          <option value={id}>{name}</option>
        {/each}
      </select>
    </label>
    <label>
      Text size
      <input type="number" required min="10" max="32" value={values.textSize} onchange={(event) => size("textSize", event.currentTarget)} />
    </label>
    <label>
      Line width
      <input type="number" required min="400" max="2000" step="20" value={values.lineWidth} onchange={(event) => size("lineWidth", event.currentTarget)} />
    </label>
    <label>
      Check spelling
      <input type="checkbox" checked={values.spellCheck} onchange={(event) => settings.change({ spellCheck: event.currentTarget.checked })} />
    </label>

    <fieldset>
      <legend>CSS snippets</legend>
      {#each settings.snippets as { name } (name)}
        <label>
          {name}
          <input type="checkbox" checked={settings.enabled.includes(name)} onchange={(event) => settings.enable(name, event.currentTarget.checked)} />
        </label>
      {:else}
        <p>Put <code>.css</code> files in <code>.nomoji/snippets</code> in the vault, and switch them on here.</p>
      {/each}
      {#if settings.snippets.length}
        <p>A snippet can change how everything looks, including what asks for your approval. Switch on only those you trust.</p>
        <button class="button" onclick={() => settings.loadSnippets()}>Read them again</button>
      {/if}
    </fieldset>
  </div>
</section>

<style>
  .view {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
  }

  header {
    display: flex;
    flex: none;
    align-items: start;
    justify-content: space-between;
    gap: 16px;
    padding: 16px 16px 12px 24px;
    border-bottom: 1px solid var(--line);
  }

  h2 {
    margin: 0;
    font-size: 16px;
    font-weight: 650;
    overflow-wrap: anywhere;
  }

  h2:focus {
    outline: none;
  }

  .body {
    display: grid;
    flex: 1;
    align-content: start;
    gap: 12px;
    min-height: 0;
    padding: 20px 24px 48px;
    overflow-y: auto;
  }

  .body > * {
    max-width: 480px;
  }

  label {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 4px 16px;
    overflow-wrap: anywhere;
  }

  select,
  input[type="number"] {
    width: 200px;
    padding: 4px 8px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--bg);
    color: var(--ink);
    font: inherit;
  }

  input[type="checkbox"] {
    margin: 0;
    accent-color: var(--accent);
  }

  fieldset {
    display: grid;
    justify-items: stretch;
    gap: 8px;
    min-width: 0;
    margin: 0;
    padding: 12px 0 0;
    border: 0;
  }

  legend {
    padding: 0;
    font-weight: 650;
  }

  p {
    margin: 0;
    color: var(--muted);
  }

  .button {
    justify-self: start;
  }
</style>
