<script lang="ts">
  import type { FileChange } from "@nomoji/ipc";
  import { describeChange, parseDiff } from "./turn";

  /** How many lines to show at first. */
  const LIMIT = 400;

  /** `bare` leaves out what happened, such as when it has yet to. */
  const { change, bare = false }: { change: FileChange; bare?: boolean } = $props();
  let all = $state(false);
  const lines = $derived(change.diff == null ? null : parseDiff(change.diff));
  const shown = $derived(all ? lines : lines?.slice(0, LIMIT));

  const MARKS = { same: " ", added: "+", removed: "-", gap: "" } as const;
</script>

<section>
  {#if !bare}<h3 title={change.path}>{describeChange(change)}</h3>{/if}
  {#if lines === null || shown == null}
    <p>The text of this change isn't known.</p>
  {:else if lines.length}
    <div class="lines">
      {#each shown as line}
        {#if line.kind === "gap"}
          <div class="gap" aria-hidden="true">⋯</div>
        {:else}
          <div class={line.kind}>
            <span class="mark" aria-hidden="true">{MARKS[line.kind]}</span>
            {#if line.kind === "added"}<ins>{line.text}</ins>
            {:else if line.kind === "removed"}<del>{line.text}</del>
            {:else}<span>{line.text}</span>{/if}
          </div>
        {/if}
      {/each}
    </div>
    {#if shown.length < lines.length}
      <button class="button" onclick={() => (all = true)}>Show all {lines.length} lines</button>
    {/if}
  {/if}
</section>

<style>
  section {
    margin-bottom: 20px;
  }

  h3 {
    margin: 0 0 6px;
    font-size: 13px;
    font-weight: 600;
    overflow-wrap: anywhere;
  }

  p {
    margin: 0;
    color: var(--muted);
  }

  .lines {
    padding: 10px 0;
    border: 1px solid var(--line);
    border-radius: var(--radius-box);
    font: 12.5px / 1.55 var(--mono);
  }

  .lines > div {
    display: grid;
    grid-template-columns: 24px minmax(0, 1fr);
    min-height: 1.55em;
    padding-right: 10px;
  }

  .mark {
    color: var(--muted);
    text-align: center;
    user-select: none;
  }

  ins,
  del,
  .same > span:last-child {
    text-decoration: none;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .added {
    background: var(--added);
  }

  .removed {
    background: var(--removed);
  }

  .lines > .gap {
    display: block;
    padding-left: 8px;
    color: var(--muted);
  }

  .button {
    margin-top: 8px;
  }
</style>
