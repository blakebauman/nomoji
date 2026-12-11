<script lang="ts">
  import Blocks from "@lucide/svelte/icons/blocks";
  import Braces from "@lucide/svelte/icons/braces";
  import Palette from "@lucide/svelte/icons/palette";
  import PenLine from "@lucide/svelte/icons/pen-line";
  import Puzzle from "@lucide/svelte/icons/puzzle";
  import X from "@lucide/svelte/icons/x";
  import { tick } from "svelte";
  import PluginSettings from "../../plugin-host/PluginSettings.svelte";
  import Shown from "../../plugin-host/Shown.svelte";
  import { THEMES } from "./themes";
  import type { Workspace } from "../../workspace/workspace.svelte";

  const { workspace }: { workspace: Workspace } = $props();
  const { settings } = $derived(workspace);
  const values = $derived(settings.values);
  let heading: HTMLElement;
  let list = $state<HTMLElement>();
  const added = $derived(workspace.plugins.tabs.all);
  const sections = $derived([
    { key: "appearance", name: "Appearance", icon: Palette },
    { key: "editing", name: "Editing", icon: PenLine },
    { key: "snippets", name: "CSS snippets", icon: Braces },
    { key: "plugins", name: "Plugins", icon: Puzzle },
    ...added.map(({ key, item }) => ({ key: `plugin:${key}`, name: item.name, icon: Blocks })),
  ]);
  let chosen = $state("appearance");
  // A plugin that is switched off takes its section along.
  const section = $derived(sections.some(({ key }) => key === chosen) ? chosen : "plugins");
  const tab = $derived(added.find(({ key }) => `plugin:${key}` === section));

  async function turnTabs(event: KeyboardEvent) {
    const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
    if (!step) return;
    event.preventDefault();
    const at = sections.findIndex(({ key }) => key === section);
    chosen = sections[(at + step + sections.length) % sections.length]?.key ?? section;
    await tick();
    list?.querySelector<HTMLElement>('[aria-selected="true"]')?.focus();
  }

  const MODES = [
    { id: "focus", name: "Focus mode", about: "Fades all but the paragraph you're in" },
    { id: "typewriter", name: "Typewriter mode", about: "Keeps the line you're on in the middle" },
    { id: "source", name: "Source mode", about: "Shows the Markdown as it's written" },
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
<section class="view" tabindex="-1" aria-labelledby="settings-title" onkeydown={keydown}>
  <header>
    <h2 id="settings-title" tabindex="-1" bind:this={heading}>Settings for {workspace.vault?.name}</h2>
    <button class="icon-button" aria-label="Close" title="Close (Esc)" onclick={() => workspace.hideView()}>
      <X size={14} />
    </button>
  </header>
  <div class="columns">
  <div class="sections" role="tablist" aria-label="Settings" aria-orientation="vertical" tabindex="-1" bind:this={list} onkeydown={turnTabs}>
    {#each sections as { key, name, icon: Icon } (key)}
      <button
        role="tab"
        id="settings-tab-{key}"
        aria-selected={key === section}
        aria-controls="settings-body"
        tabindex={key === section ? 0 : -1}
        onclick={() => (chosen = key)}
       title={name}><Icon size={16} /><span>{name}</span></button>
    {/each}
  </div>
  <div class="body" id="settings-body" role="tabpanel" aria-labelledby="settings-tab-{section}">
    {#if tab}
      {#key tab.key}<Shown show={tab.item.show} />{/key}
    {:else if section === "appearance"}
    <fieldset>
      <legend>Theme</legend>
      <div class="themes">
        {#each THEMES as { id, name, scheme } (id)}
          <label class="theme">
            <input type="radio" name="theme" value={id} checked={values.theme === id} onchange={() => settings.change({ theme: id })} />
            <span class="swatch" aria-hidden="true">
              {#each scheme ? [scheme] : ["light", "dark"] as shade (shade)}
                <span class="sample" data-theme={id} style:color-scheme={shade}>
                  <span class="side"></span>
                  <span class="page"><b>Aa</b><i></i></span>
                </span>
              {/each}
            </span>
            <span>{name}</span>
          </label>
        {/each}
      </div>
    </fieldset>
    <label>
      Text size
      <input type="number" required min="10" max="32" value={values.textSize} onchange={(event) => size("textSize", event.currentTarget)} />
    </label>
    <label>
      Line width
      <input type="number" required min="400" max="2000" step="20" value={values.lineWidth} onchange={(event) => size("lineWidth", event.currentTarget)} />
    </label>
    {:else if section === "editing"}
    <label>
      Check spelling
      <input class="switch" type="checkbox" checked={values.spellCheck} onchange={(event) => settings.change({ spellCheck: event.currentTarget.checked })} />
    </label>

    <fieldset>
      <legend>Modes</legend>
      {#each MODES as { id, name, about } (id)}
        <label>
          <span>{name}<span class="about">{about}</span></span>
          <input class="switch" type="checkbox" aria-label={name} bind:checked={workspace.modes[id]} />
        </label>
      {/each}
      <p>They stay on until NOMOJI closes.</p>
    </fieldset>
    {:else if section === "snippets"}
    <fieldset>
      <legend>CSS snippets</legend>
      {#each settings.snippets as { name } (name)}
        <label>
          {name}
          <input class="switch" type="checkbox" checked={settings.enabled.includes(name)} onchange={(event) => settings.enable(name, event.currentTarget.checked)} />
        </label>
      {:else}
        <p>Put <code>.css</code> files in <code>.nomoji/snippets</code> in the vault, and switch them on here.</p>
      {/each}
      {#if settings.snippets.length}
        <p>A snippet can change how everything looks, including what asks for your approval. Switch on only those you trust.</p>
        <button class="button" onclick={() => settings.loadSnippets()}>Read them again</button>
      {/if}
    </fieldset>

    {:else}
    <PluginSettings plugins={workspace.plugins} />
    {/if}
  </div>
  </div>
</section>

<style>
  .view {
    container: settings / inline-size;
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
  }

  h2 {
    margin: 0;
    font-size: 16px;
    font-weight: 650;
    overflow-wrap: anywhere;
  }

  .view:focus,
  h2:focus {
    outline: none;
  }

  .columns {
    display: flex;
    flex: 1;
    min-height: 0;
  }

  .sections {
    flex: 0 0 176px;
    padding: 8px;
    overflow-y: auto;
  }

  .sections button {
    display: flex;
    align-items: center;
    gap: 9px;
    width: 100%;
    min-height: 36px;
    padding: 4px 12px;
    border-radius: var(--radius);
    color: var(--muted);
    font-size: 14px;
    text-align: left;
    overflow-wrap: anywhere;
  }

  .sections :global(svg) {
    flex: none;
  }

  .sections button:hover {
    background: var(--hover);
  }

  .sections [aria-selected="true"] {
    background: var(--selected);
    color: var(--accent);
  }

  .themes {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(124px, 1fr));
    gap: 14px 12px;
  }

  .theme {
    position: relative;
    display: grid;
    justify-content: stretch;
    gap: 5px;
  }

  .theme input {
    position: absolute;
    top: 6px;
    right: 6px;
    z-index: 1;
    margin: 0;
  }

  /* The ring around the theme says it is chosen, and so does this. */
  .theme input:not(:checked) {
    opacity: 0;
  }

  .swatch {
    display: flex;
    height: 68px;
    overflow: hidden;
    border: 1px solid var(--edge);
    border-radius: var(--radius-box);
  }

  .theme:has(:checked) .swatch {
    border-color: var(--accent);
    box-shadow: 0 0 0 1px var(--accent);
  }

  .theme:has(:focus-visible) .swatch {
    outline: 2px solid var(--accent);
    outline-offset: 3px;
  }

  .sample {
    display: flex;
    flex: 1;
    background: var(--bg);
    color: var(--ink);
  }

  .side {
    flex: 0 0 30%;
    border-right: 1px solid var(--line);
    background: var(--panel);
  }

  .page {
    flex: 1;
    padding: 10px 8px;
  }

  .page i {
    display: block;
    width: 80%;
    height: 4px;
    margin-top: 5px;
    border-radius: 2px;
    background: var(--accent);
  }

  @container settings (max-width: 420px) {
    .sections {
      flex-basis: 44px;
      padding: 8px 4px;
    }

    .sections button {
      justify-content: center;
      padding: 4px;
    }

    .sections span {
      position: absolute;
      width: 1px;
      height: 1px;
      overflow: hidden;
      clip-path: inset(50%);
    }
  }

  .body {
    display: grid;
    flex: 1;
    grid-template-columns: minmax(0, 1fr);
    align-content: start;
    min-width: 0;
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

  input[type="number"] {
    width: 200px;
    padding: 5px 12px;
    border: 1px solid var(--edge);
    border-radius: var(--radius-control);
    background: var(--field);
    color: var(--ink);
    font: inherit;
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

  label + fieldset {
    margin-top: 12px;
  }

  legend {
    padding: 0;
    font-weight: 650;
  }

  p {
    margin: 0;
    color: var(--muted);
  }

  .about {
    display: block;
    color: var(--muted);
  }

  .button {
    justify-self: start;
  }
</style>
