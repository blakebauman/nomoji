<script lang="ts">
  import X from "@lucide/svelte/icons/x";
  import { tick } from "svelte";
  import type { Workspace } from "../../workspace/workspace.svelte";
  import AgentForm from "./AgentForm.svelte";
  import ApprovalItem from "./ApprovalItem.svelte";
  import Connect from "./Connect.svelte";
  import RunItem from "./RunItem.svelte";

  /** One agent, or with `null`, what it takes to add one. */
  const { workspace, id }: { workspace: Workspace; id: string | null } = $props();
  let editing = $state(false);
  let intent = $state("");
  let key = $state("");
  let busy = $state(false);
  let heading = $state<HTMLElement>();

  const agent = $derived(workspace.agents.list.find(({ settings }) => settings.id === id));
  const settings = $derived(agent?.settings);
  const approvals = $derived(workspace.agents.approvals.filter(({ actor }) => actor.id === id));
  const runs = $derived(workspace.agents.runs.filter((run) => run.agent === id).reverse());
  const running = $derived(runs.some((run) => run.status === "running"));
  const needsKey = $derived(
    !!settings?.model && settings.model.provider.kind !== "compatible" && !agent?.hasKey,
  );
  const offersKey = $derived(!!settings?.model && !agent?.hasKey);

  // It takes the place of what the user was doing.
  $effect(() => heading?.focus());

  async function refocus() {
    await tick();
    heading?.focus();
  }

  async function start(event?: SubmitEvent) {
    event?.preventDefault();
    if (!id || busy || needsKey || running || !intent.trim()) return;
    busy = true;
    if (await workspace.runAgent(id, intent)) intent = "";
    busy = false;
  }

  const stoppable = $derived(running || !!agent?.turn || approvals.length > 0);

  $effect(() => {
    if (!settings) return;
    const { id, name } = settings;
    return workspace.commands.register([
      { id: "agent.stop", name: `Stop ${name}`, when: () => stoppable, run: () => workspace.stopAgent(id) },
      { id: "agent.settings", name: `Change ${name}`, run: () => (editing = true) },
    ]);
  });

  async function saveKey(event: SubmitEvent) {
    event.preventDefault();
    if (!id || !(await workspace.saveKey(id, key))) return;
    key = "";
    await refocus();
  }

  function saved(saved: string) {
    if (id === null) workspace.showAgent(saved);
    else {
      editing = false;
      refocus();
    }
  }

  function cancel() {
    if (id === null) workspace.hideView();
    else {
      editing = false;
      refocus();
    }
  }

  function keydown(event: KeyboardEvent) {
    if (event.key !== "Escape") return;
    event.preventDefault();
    if (editing) cancel();
    else workspace.hideView();
  }
</script>

<!-- A button that goes away leaves the keyboard with the page. -->
<svelte:body onkeydown={(event) => event.target === document.body && keydown(event)} />

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<section class="view" aria-labelledby="agent-title" onkeydown={keydown}>
  <header>
    <div class="title">
      <h2 id="agent-title" tabindex="-1" bind:this={heading}>{id === null ? "New agent" : (settings?.name ?? id)}</h2>
      {#if settings && !editing}
        <p>
          {settings.model
            ? `${settings.model.name}, at ${agent?.host ?? "an unknown address"}`
            : "Another program, over MCP"}
          · {settings.write.length ? `Can change ${settings.write.join(", ")}` : "Can't change anything"}
        </p>
      {/if}
    </div>
    <div class="actions">
      {#if settings && !editing}
        {#if stoppable}
          <button class="button" onclick={() => id && workspace.stopAgent(id)}>Stop</button>
        {/if}
        <button class="button" onclick={() => (editing = true)}>Settings</button>
      {/if}
    </div>
    <button class="icon-button close" aria-label="Close" title="Close (Esc)" onclick={() => workspace.hideView()}>
      <X size={14} />
    </button>
  </header>

  <div class="body">
    {#if id === null || (editing && agent)}
      <AgentForm {workspace} {agent} onsaved={saved} oncancel={cancel} />
    {:else if agent && settings}
      {#each approvals as approval (approval.ticket)}
        <ApprovalItem {workspace} {approval} />
      {/each}

      {#if offersKey}
        <form onsubmit={saveKey}>
          <label for="agent-key">Key for {agent.host}{needsKey ? "" : ", if it needs one"}</label>
          <div class="row">
            <input id="agent-key" type="password" autocomplete="off" required bind:value={key} />
            <button class="button">Save key</button>
          </div>
          <p>It is kept in your system's keychain, and only ever sent to {agent.host}.</p>
        </form>
      {/if}

      {#if settings.model}
        <form onsubmit={start}>
          <label for="agent-intent">What should {settings.name} do?</label>
          <textarea
            id="agent-intent"
            rows="3"
            bind:value={intent}
            onkeydown={(event) => {
              if (event.key === "Enter" && (event.metaKey || event.ctrlKey)) start();
            }}
          ></textarea>
          <div class="row">
            <p>Whatever it reads is sent to {agent.host}.</p>
            <button class="button main" disabled={busy || needsKey || running || !intent.trim()}>Start</button>
          </div>
        </form>
      {:else}
        <Connect {workspace} {agent} />
      {/if}

      {#if agent.turn && !running}
        <button class="button show" onclick={() => agent.turn && workspace.showTurn(agent.turn)}>Show what it is doing</button>
      {/if}

      {#each runs as run (run.id)}
        <RunItem {workspace} {run} />
      {/each}
    {:else if workspace.agents.error}
      <p role="status">Couldn't read the agents: {workspace.agents.error}</p>
    {:else}
      <p>There is no agent called {id} any more.</p>
    {/if}
  </div>
</section>

<style>
  .view {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
    container-type: inline-size;
  }

  header {
    display: grid;
    flex: none;
    grid-template: "title actions close" / minmax(0, 1fr) auto auto;
    align-items: start;
    column-gap: 8px;
    padding: 16px 16px 12px 24px;
  }

  .title {
    grid-area: title;
    min-width: 0;
  }

  .close {
    grid-area: close;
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

  p {
    margin: 2px 0 0;
    color: var(--muted);
    overflow-wrap: anywhere;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    grid-area: actions;
    align-items: center;
    gap: 8px;
  }

  .actions:empty {
    display: none;
  }

  @container (max-width: 420px) {
    header {
      grid-template: "title close" "actions actions" / minmax(0, 1fr) auto;
    }

    .actions {
      margin-top: 10px;
    }
  }

  .body {
    display: grid;
    flex: 1;
    align-content: start;
    gap: 20px;
    min-height: 0;
    padding: 20px 24px 48px;
    overflow-y: auto;
  }

  .body > :global(*) {
    min-width: 0;
    max-width: 720px;
  }

  form {
    display: grid;
    gap: 6px;
  }

  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: end;
    gap: 8px;
  }

  .row p {
    flex: 1;
    margin: 0;
  }

  input {
    flex: 1;
    min-width: 160px;
    padding: 5px 12px;
    border: 1px solid var(--edge);
    border-radius: var(--radius-control);
    background: var(--field);
  }

  .show {
    justify-self: start;
  }
</style>
