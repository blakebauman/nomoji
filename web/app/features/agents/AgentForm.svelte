<script lang="ts">
  import type { AgentInfo, AgentSettings } from "@nomoji/ipc";
  import { untrack } from "svelte";
  import type { Workspace } from "../../workspace/workspace.svelte";
  import { idFor, linesOf, NEW_AGENT } from "./agent";

  const {
    workspace,
    agent,
    onsaved,
    oncancel,
  }: {
    workspace: Workspace;
    /** The agent to change. Without one, this adds one. */
    agent: AgentInfo | undefined;
    onsaved: (id: string) => void;
    oncancel: () => void;
  } = $props();

  const first = untrack(() => agent?.settings ?? NEW_AGENT);
  const model = first.model ?? { ...NEW_AGENT.model, name: "", instructions: "" };
  let name = $state(first.name);
  let runsHere = $state(first.model !== null && first.model !== undefined);
  let provider = $state<"anthropic" | "openai" | "compatible">(
    first.model?.provider.kind ?? "anthropic",
  );
  let url = $state(
    first.model?.provider.kind === "compatible"
      ? first.model.provider.url
      : "http://localhost:11434/v1",
  );
  let modelName = $state(model.name);
  let instructions = $state(model.instructions);
  let read = $state(first.read.join("\n"));
  let write = $state(first.write.join("\n"));
  const approve = $state({ ...first.approve });
  const limits = $state({ ...first.limits });
  let pluginTools = $state(first.pluginTools);
  let removing = $state(false);

  const APPROVE = [
    { id: "turns", label: "Beginning each turn" },
    { id: "deletes", label: "Deleting a note it didn't create" },
    { id: "moves", label: "Moving more than a few notes" },
    { id: "overwrites", label: "Changing what you have written" },
  ] as const;

  const LIMITS = [
    { id: "files", label: "Notes" },
    { id: "bytes", label: "Bytes written" },
    { id: "minutes", label: "Minutes" },
    { id: "tokens", label: "Tokens" },
  ] as const;

  async function save(event: SubmitEvent) {
    event.preventDefault();
    const taken = workspace.agents.list.map(({ settings }) => settings.id);
    const id = agent ? first.id : idFor(name, taken);
    const settings: AgentSettings = {
      id,
      name: name.trim(),
      read: linesOf(read),
      write: linesOf(write),
      approve: { ...approve },
      limits: { ...limits },
      pluginTools,
      model: runsHere
        ? {
            provider: provider === "compatible" ? { kind: provider, url: url.trim() } : { kind: provider },
            name: modelName.trim(),
            instructions: instructions.trim(),
          }
        : null,
    };
    if (await workspace.saveAgent(settings, !agent)) onsaved(id);
  }

  async function remove() {
    if (await workspace.removeAgent(first.id)) workspace.hideView();
  }

  function focusNew(element: HTMLElement) {
    if (!agent) element.focus();
  }
</script>

<form onsubmit={save}>
  <label>Name <input required use:focusNew bind:value={name} /></label>

  <fieldset>
    <legend>Runs in</legend>
    <label class="check"><input type="radio" bind:group={runsHere} value={true} /> NOMOJI, on a model you choose</label>
    <label class="check"><input type="radio" bind:group={runsHere} value={false} /> Another program, which connects over MCP</label>
  </fieldset>

  {#if runsHere}
    <label>
      Provider
      <select
        bind:value={provider}
        onchange={() => (modelName = provider === "anthropic" ? (NEW_AGENT.model?.name ?? "") : "")}
      >
        <option value="anthropic">Anthropic</option>
        <option value="openai">OpenAI</option>
        <option value="compatible">Another, or this computer</option>
      </select>
    </label>
    {#if provider === "compatible"}
      <label>Address <input type="url" required bind:value={url} /></label>
    {/if}
    <label>Model <input required spellcheck="false" bind:value={modelName} /></label>
    <label>Instructions <textarea rows="4" bind:value={instructions}></textarea></label>
    {#if agent?.hasKey}
      <button class="button start" type="button" onclick={() => workspace.removeKey(first.id)}>Remove the key for {agent.host}</button>
    {/if}
  {/if}

  <label>
    Notes it can read
    <textarea rows="2" spellcheck="false" aria-describedby="scope-help" bind:value={read}></textarea>
  </label>
  <label>
    Notes it can change
    <textarea rows="2" spellcheck="false" aria-describedby="scope-help" bind:value={write}></textarea>
  </label>
  <p id="scope-help">One pattern on each line. <code>Projects/**</code> is everything in Projects, and <code>**</code> is every note.</p>

  <label class="check"><input type="checkbox" bind:checked={pluginTools} /> It can use tools that plugins add</label>

  <fieldset>
    <legend>Ask you before</legend>
    {#each APPROVE as { id, label } (id)}
      <label class="check"><input type="checkbox" bind:checked={approve[id]} /> {label}</label>
    {/each}
  </fieldset>

  <fieldset>
    <legend>The most for one turn</legend>
    <div class="limits">
      {#each LIMITS as { id, label } (id)}
        <label>{label} <input type="number" required min="1" max="1000000000" step="1" bind:value={limits[id]} /></label>
      {/each}
    </div>
  </fieldset>

  <div class="actions">
    {#if agent}
      {#if removing}
        <span>Its history stays.</span>
        <button class="button" type="button" onclick={remove}>Remove {first.name}</button>
      {:else}
        <button class="button" type="button" onclick={() => (removing = true)}>Remove…</button>
      {/if}
    {/if}
    <span class="space"></span>
    <button class="button" type="button" onclick={oncancel}>Cancel</button>
    <button class="button main">{agent ? "Save" : "Add agent"}</button>
  </div>
</form>

<style>
  form {
    display: grid;
    gap: 14px;
  }

  label {
    display: grid;
    gap: 4px;
  }

  fieldset {
    display: grid;
    gap: 6px;
    min-width: 0;
    margin: 0;
    padding: 0;
    border: 0;
  }

  legend {
    margin-bottom: 4px;
    padding: 0;
  }

  .check {
    display: flex;
    align-items: baseline;
    gap: 8px;
  }

  input:not([type="radio"], [type="checkbox"]),
  select {
    width: 100%;
    padding: 4px 8px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--bg);
    color: var(--ink);
    font: inherit;
  }

  input[type="radio"],
  input[type="checkbox"] {
    flex: none;
    margin: 0;
    accent-color: var(--accent);
  }

  .limits {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(110px, 1fr));
    gap: 8px;
  }

  p {
    margin: -8px 0 0;
    color: var(--muted);
  }

  .start {
    justify-self: start;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }

  .actions span {
    color: var(--muted);
  }

  .space {
    flex: 1;
  }
</style>
