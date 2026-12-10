<script lang="ts">
  import type { PluginInfo } from "@nomoji/ipc";
  import type { Plugins } from "./plugins.svelte";

  const { plugins }: { plugins: Plugins } = $props();
  /** The plugin that the user is about to allow. */
  let asking = $state<string | null>(null);

  // The folder is not watched.
  $effect(() => {
    plugins.load().catch(() => {});
  });

  function describe({ id, state }: PluginInfo): string | null {
    if (plugins.failures[id]) return `It couldn't start: ${plugins.failures[id]}`;
    if (state.kind === "broken") return state.message;
    if (state.kind === "changed") return "Its files have changed since you switched it on, so it's off.";
    return null;
  }

  function change(info: PluginInfo, input: HTMLInputElement) {
    if (!input.checked) {
      plugins.allow(info, false);
      return;
    }
    input.checked = false;
    asking = info.id;
  }

  function allow(info: PluginInfo) {
    asking = null;
    plugins.allow(info, true);
  }

  function focusNew(element: HTMLElement) {
    element.focus();
  }
</script>

<fieldset>
  <legend>Plugins</legend>
  {#each plugins.list as info (info.id)}
    {@const problem = describe(info)}
    <div class="plugin">
      <label>
        <span>{info.name} <span class="muted">{info.version}</span></span>
        <input
          type="checkbox"
          disabled={info.state.kind === "broken"}
          checked={info.state.kind === "on"}
          onchange={(event) => change(info, event.currentTarget)}
        />
      </label>
      {#if info.description}<p>{info.description}</p>{/if}
      {#if problem}<p class="problem">{problem}</p>{/if}
      {#if asking === info.id}
        <div class="ask" role="group" aria-label="Switch on {info.name}?">
          <p>
            It will be able to do all that NOMOJI can: read, change and delete your notes, approve what agents ask for,
            and send what it finds elsewhere. Switch it on only if you trust whoever made it.
          </p>
          <button class="button" onclick={() => allow(info)}>Switch on {info.name}</button>
          <button class="button" use:focusNew onclick={() => (asking = null)}>Cancel</button>
        </div>
      {/if}
    </div>
  {:else}
    <p>Put a plugin's folder in <code>.nomoji/plugins</code> in the vault, and switch it on here.</p>
  {/each}
  {#if plugins.list.length}
    <button class="button start" onclick={() => plugins.load().catch(() => {})}>Look for plugins again</button>
  {/if}
</fieldset>

<style>
  fieldset {
    display: grid;
    gap: 12px;
    min-width: 0;
    margin: 0;
    padding: 12px 0 0;
    border: 0;
  }

  legend {
    padding: 0;
    font-weight: 650;
  }

  .plugin {
    display: grid;
    gap: 4px;
  }

  label {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    overflow-wrap: anywhere;
  }

  input {
    margin: 0;
    accent-color: var(--accent);
  }

  p {
    margin: 0;
    color: var(--muted);
  }

  .muted {
    color: var(--muted);
  }

  .problem {
    color: var(--danger);
  }

  .ask {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    padding: 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
  }

  .ask p {
    color: var(--ink);
  }

  .start {
    justify-self: start;
  }
</style>
