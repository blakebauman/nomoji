<script lang="ts">
  import X from "@lucide/svelte/icons/x";
  import { commands, type RevertInfo, type RevertResolution, type TurnDetails } from "@nomoji/ipc";
  import { createEditor } from "@nomoji/editor";
  import { tick } from "svelte";
  import { createHost } from "../../workspace/host";
  import type { Workspace } from "../../workspace/workspace.svelte";
  import Diff from "./Diff.svelte";
  import RevertChoices from "./RevertChoices.svelte";
  import { actorName, describeTurn, formatTime, isPlugin, parseMemo } from "./turn";

  const { workspace, id }: { workspace: Workspace; id: string } = $props();
  let details = $state.raw<TurnDetails | null>(null);
  let error = $state<string | null>(null);
  /** Set while the user is choosing how to revert. */
  let plan = $state.raw<RevertInfo | null>(null);
  let busy = $state(false);
  let replying = $state(false);
  let reply = $state("");
  let heading = $state<HTMLElement>();

  $effect(() => {
    workspace.historyVersion;
    let current = true;
    commands.turnDetails(id).then((result) => {
      if (!current) return;
      error = result.status === "error" ? result.error.message : null;
      if (result.status === "ok") details = result.data;
    });
    return () => {
      current = false;
    };
  });

  const turn = $derived(details?.turn);
  const text = $derived(details?.memo);
  const memo = $derived(text == null ? null : parseMemo(text));
  const body = $derived(memo?.body);
  const canRevert = $derived(
    !!turn &&
      turn.files > 0 &&
      (turn.status === "completed" ||
        turn.status === "abandoned" ||
        // The user's own turn ends when they ask.
        (turn.status === "active" && turn.actor.kind === "human")),
  );
  const status = $derived(
    !turn
      ? ""
      : turn.status === "reverted"
        ? "reverted"
        : turn.status === "active"
          ? "in progress"
          : turn.status === "abandoned"
            ? "abandoned"
            : "",
  );

  // It takes the place of what the user was doing.
  $effect(() => heading?.focus());

  function focus(element: HTMLElement) {
    element.focus();
  }

  /** Renders Markdown. */
  function render(parent: HTMLElement, doc: string) {
    const editor = createEditor({
      parent,
      doc,
      label: "Memo",
      readOnly: true,
      onChange: () => {},
      host: createHost(workspace, () => "memo.md"),
      suggest: () => [],
    });
    return { update: (next: string) => editor.replace(next), destroy: () => editor.destroy() };
  }

  async function startRevert() {
    busy = true;
    const found = await workspace.planRevert(id);
    if (found) {
      const simple = found.files.every(
        ({ action, nameTaken }) =>
          !nameTaken && action.kind !== "conflict" && action.kind !== "unavailable",
      );
      if (simple) await workspace.revert(id, found, new Map());
      else plan = found;
    }
    busy = false;
    await refocus();
  }

  async function finishRevert(resolutions: Map<string, RevertResolution>) {
    if (!plan) return;
    busy = true;
    if (await workspace.revert(id, plan, resolutions)) plan = null;
    // The files may have changed since.
    else plan = (await workspace.planRevert(id, true)) ?? null;
    busy = false;
    await refocus();
  }

  async function accept() {
    await workspace.acceptTurn(id);
    await refocus();
  }

  async function sendReply(event: SubmitEvent) {
    event.preventDefault();
    if (!(await workspace.replyTo(id, reply))) return;
    replying = false;
    await refocus();
  }

  const canContinue = $derived(
    workspace.agents.list.some(
      ({ settings }) =>
        turn?.actor.kind === "agent" && settings.id === turn.actor.id && settings.model,
    ),
  );

  async function carryOn() {
    if (!turn?.reply) return;
    const agent = turn.actor.id;
    const intent = `The user replied to your turn ${id}. Ask for your next turn with that as replies_to. They said: ${turn.reply}`;
    if (await workspace.runAgent(agent, intent)) workspace.showAgent(agent);
  }

  $effect(() => {
    const idle = () => !plan && !busy;
    const ended = () => turn?.actor.kind === "agent" && turn.status !== "active";
    const begin = () => {
      reply = turn?.reply ?? "";
      replying = true;
    };
    return workspace.commands.register([
      { id: "turn.accept", name: "Accept this turn", when: () => idle() && !!turn?.awaitsReview, run: accept },
      { id: "turn.revert", name: "Revert this turn", when: () => idle() && canRevert, run: startRevert },
      { id: "turn.reply", name: "Reply to this turn", when: () => idle() && ended(), run: begin },
    ]);
  });

  /** Takes the keyboard back from a button that has gone. */
  async function refocus() {
    await tick();
    heading?.focus();
  }

  function keydown(event: KeyboardEvent) {
    if (event.key !== "Escape") return;
    event.preventDefault();
    if (plan || replying) {
      plan = null;
      replying = false;
      refocus();
    } else workspace.hideView();
  }
</script>

<!-- A button that goes away leaves the keyboard with the page. -->
<svelte:body onkeydown={(event) => event.target === document.body && keydown(event)} />

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<section class="view" aria-labelledby="turn-title" onkeydown={keydown}>
  {#if error}
    <p class="problem" role="status">Couldn't show this turn: {error}</p>
  {:else if turn}
    <header>
      <div class="title">
        <h2 id="turn-title" tabindex="-1" bind:this={heading}>{turn.intent ?? describeTurn(turn)}</h2>
        <p>
          {actorName(turn.actor)} · {formatTime(turn.completed ?? turn.started)}{status ? ` · ${status}` : ""}
        </p>
      </div>
      <div class="actions">
        {#if !plan}
          {#if turn.actor.kind === "agent" && !isPlugin(turn.actor) && turn.status !== "active"}
            <button
              class="button"
              onclick={() => {
                reply = turn.reply ?? "";
                replying = !replying;
              }}
              aria-expanded={replying}>Reply</button
            >
          {/if}
          {#if canRevert}
            <button class="button" disabled={busy} onclick={startRevert}>Revert</button>
          {/if}
          {#if turn.awaitsReview}
            <button class="button main" disabled={busy} onclick={accept}>Accept</button>
          {/if}
        {/if}
      </div>
      <button class="icon-button close" aria-label="Close" title="Close (Esc)" onclick={() => workspace.hideView()}>
        <X size={14} />
      </button>
    </header>

    {#if replying}
      <form onsubmit={sendReply}>
        <label for="turn-reply">What should {actorName(turn.actor)} do next?</label>
        <textarea id="turn-reply" rows="3" use:focus bind:value={reply}></textarea>
        <div>
          <button class="button" type="button" onclick={() => (replying = false)}>Cancel</button>
          <button class="button main">Send reply</button>
        </div>
      </form>
    {:else if turn.reply}
      <p class="reply">
        <strong>Your reply, waiting for {actorName(turn.actor)}:</strong>
        {turn.reply}
        {#if canContinue}
          <button class="button" onclick={carryOn}>Have it continue</button>
        {/if}
      </p>
    {/if}

    {#if plan}
      {#key plan}
        <RevertChoices {plan} {busy} oncancel={() => (plan = null)} onconfirm={finishRevert} />
      {/key}
    {:else}
      <div class="body" class:with-memo={memo !== null}>
        {#if memo}
          <article aria-label="Memo">
            {#if body}<div class="memo" use:render={body}></div>{/if}
            {#if memo.openQuestions.length}
              <h3>Open questions</h3>
              <ul>
                {#each memo.openQuestions as question}<li>{question}</li>{/each}
              </ul>
            {/if}
            {#if memo.next}
              <h3>Next</h3>
              <p>{memo.next}</p>
            {/if}
          </article>
        {/if}
        <div class="diffs">
          {#if turn.intent && turn.changes.length !== 1}<p class="summary">{describeTurn(turn)}</p>{/if}
          {#if turn.reason}<p class="summary">{turn.reason}</p>{/if}
          {#each turn.changes as change (change.path)}
            <Diff {change} />
          {/each}
          {#if turn.files > turn.changes.length}
            <p>Showing the first {turn.changes.length} of {turn.files} files.</p>
          {/if}
        </div>
      </div>
    {/if}
  {/if}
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

  header p,
  .problem,
  .summary {
    margin: 2px 0 0;
    color: var(--muted);
  }

  .problem {
    padding: 24px;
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

  form {
    display: grid;
    flex: none;
    gap: 8px;
    padding: 12px 24px;
    border-bottom: 1px solid var(--line);
    background: var(--panel);
  }

  form div {
    display: flex;
    justify-content: end;
    gap: 8px;
  }

  .reply .button {
    margin-left: 8px;
  }

  .reply {
    flex: none;
    margin: 0;
    padding: 10px 24px;
    border-bottom: 1px solid var(--line);
    background: var(--panel);
    overflow-wrap: anywhere;
  }

  .body {
    display: grid;
    flex: 1;
    align-content: start;
    gap: 24px;
    min-height: 0;
    padding: 20px 24px 48px;
    overflow-y: auto;
  }

  .diffs {
    min-width: 0;
    max-width: 900px;
  }

  .summary {
    margin: 0 0 14px;
  }

  article {
    min-width: 0;
    max-width: 70ch;
    overflow-wrap: anywhere;
  }

  article h3 {
    margin: 16px 0 4px;
    font-size: 13px;
  }

  article p,
  article ul {
    margin: 0;
  }

  article ul {
    padding-left: 20px;
  }

  .memo :global(.cm-content) {
    padding: 0;
    min-height: 0;
  }

  .memo :global(.cm-scroller) {
    font-size: 14px;
  }

  @container (min-width: 720px) {
    .with-memo {
      grid-template-columns: minmax(0, 2fr) minmax(0, 3fr);
      grid-template-rows: minmax(0, 1fr);
      overflow: hidden;
    }

    .with-memo > * {
      max-height: 100%;
      overflow-y: auto;
    }
  }
</style>
