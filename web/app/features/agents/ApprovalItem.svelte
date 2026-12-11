<script lang="ts">
  import type { ApprovalInfo } from "@nomoji/ipc";
  import type { Workspace } from "../../workspace/workspace.svelte";
  import Diff from "../turn-timeline/Diff.svelte";
  import { describeWants } from "./agent";

  const { workspace, approval }: { workspace: Workspace; approval: ApprovalInfo } = $props();
  const { wants, ticket } = $derived(approval);
  const what = $derived(describeWants(wants));
  let busy = $state(false);

  async function decide(decision: () => Promise<unknown>) {
    busy = true;
    await decision();
    busy = false;
  }
</script>

<section aria-label={what}>
  <h3>{what}</h3>
  {#if wants.kind === "turn"}
    <p>{wants.intent}</p>
  {:else if wants.change.diff}
    <Diff change={wants.change} bare />
  {/if}
  <div>
    <button class="button" disabled={busy} onclick={() => decide(() => workspace.deny(ticket))}>Deny</button>
    {#if wants.kind === "change"}
      <button class="button" disabled={busy} onclick={() => decide(() => workspace.approve(ticket, true))}
        >Allow for the rest of this turn</button
      >
    {/if}
    <button class="button main" disabled={busy} onclick={() => decide(() => workspace.approve(ticket, false))}>Allow</button>
  </div>
</section>

<style>
  section {
    padding: 12px 14px;
    border: 1px solid var(--accent);
    border-radius: var(--radius-box);
  }

  h3 {
    margin: 0 0 6px;
    font-size: 13px;
    overflow-wrap: anywhere;
  }

  p {
    margin: 0 0 10px;
    overflow-wrap: anywhere;
  }

  div {
    display: flex;
    flex-wrap: wrap;
    justify-content: end;
    gap: 8px;
  }
</style>
