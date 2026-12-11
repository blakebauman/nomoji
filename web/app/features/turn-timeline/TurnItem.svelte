<script lang="ts">
  import type { TurnInfo } from "@nomoji/ipc";
  import type { Workspace } from "../../workspace/workspace.svelte";
  import { actorName, describeTurn, formatTime } from "./turn";

  const { workspace, turn }: { workspace: Workspace; turn: TurnInfo } = $props();
  const status = $derived(
    turn.status === "reverted"
      ? "Reverted"
      : turn.status === "active"
        ? "In progress"
        : turn.reply
          ? "Replied"
          : turn.awaitsReview
            ? "To review"
            : turn.status === "abandoned"
              ? "Abandoned"
              : "",
  );
</script>

<button
  class="turn"
  class:reverted={turn.status === "reverted"}
  aria-current={workspace.viewedTurn === turn.id ? "true" : undefined}
  onclick={() => workspace.showTurn(turn.id)}
>
  <span class="what">{turn.intent ?? describeTurn(turn)}</span>
  <span class="who">
    <span>{actorName(turn.actor)} · {formatTime(turn.completed ?? turn.started)}</span>
    {#if status}<span class="badge">{status}</span>{/if}
  </span>
</button>

<style>
  .turn {
    display: block;
    width: 100%;
    padding: 6px 8px;
    border-radius: var(--radius);
    text-align: left;
  }

  .turn:hover {
    background: var(--hover);
  }

  .turn[aria-current] {
    background: var(--selected);
  }

  .what {
    display: -webkit-box;
    overflow: hidden;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    overflow-wrap: anywhere;
  }

  .reverted .what {
    color: var(--muted);
    text-decoration: line-through;
  }

  .who {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    align-items: center;
    gap: 2px 8px;
    margin-top: 2px;
    color: var(--muted);
    font-size: 12px;
  }
</style>
