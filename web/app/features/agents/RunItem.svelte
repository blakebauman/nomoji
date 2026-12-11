<script lang="ts">
  import { commands, type RunInfo } from "@nomoji/ipc";
  import type { Workspace } from "../../workspace/workspace.svelte";
  import { formatTime, parseMemo } from "../turn-timeline/turn";
  import { describeStep } from "./agent";

  const { workspace, run }: { workspace: Workspace; run: RunInfo } = $props();
  let memo = $state<string | null>(null);

  const STATUS = { running: "Working", done: "Done", stopped: "Stopped", failed: "Failed" };
  const sent = $derived(run.steps.filter((step) => step.kind === "network").length);

  $effect(() => {
    if (run.status !== "done" || !run.turn) return;
    let current = true;
    commands.turnDetails(run.turn).then((result) => {
      if (!current || result.status === "error" || result.data.memo === null) return;
      memo = parseMemo(result.data.memo ?? "").body;
    });
    return () => {
      current = false;
    };
  });
</script>

<article aria-label={run.intent}>
  <header>
    <h3>{run.intent}</h3>
    <span class="badge" role="status">{STATUS[run.status]}</span>
  </header>
  {#if run.error}<p class="problem">{run.error}</p>{/if}
  {#if memo}<p class="memo">{memo}</p>{/if}
  {#if run.turn}
    <button class="button" onclick={() => run.turn && workspace.showTurn(run.turn)}>
      {run.status === "done" ? "Review what it did" : "Show its changes"}
    </button>
  {/if}
  <details open={run.status === "running"}>
    <summary>{run.steps.length} steps, {run.tokens.toLocaleString()} tokens, sent {sent} {sent === 1 ? "request" : "requests"}</summary>
    <ol>
      {#each run.steps as step}
        {#if step.kind === "said"}
          <li class="said">{step.text}</li>
        {:else if step.kind === "network"}
          <li class="muted">Asked its model at {step.host} · {formatTime(step.at)}</li>
        {:else}
          <li>
            {describeStep(step)}{#if step.error}<span class="problem">: {step.error}</span>{/if}
          </li>
        {/if}
      {/each}
    </ol>
  </details>
</article>

<style>
  article {
    padding-top: 14px;
    border-top: 1px solid var(--line);
    overflow-wrap: anywhere;
  }

  header {
    display: flex;
    align-items: start;
    justify-content: space-between;
    gap: 16px;
    color: var(--muted);
  }

  h3 {
    margin: 0;
    color: var(--ink);
    font-size: 13px;
  }

  p {
    margin: 6px 0;
  }

  .memo,
  .said {
    white-space: pre-wrap;
  }

  .problem {
    color: var(--danger);
  }

  .button {
    margin: 4px 0;
  }

  summary,
  .muted {
    color: var(--muted);
  }

  summary {
    padding: 4px 0;
  }

  ol {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    padding: 2px 0;
  }
</style>
