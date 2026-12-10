<script lang="ts">
  import { title } from "../../workspace/paths";
  import type { Workspace } from "../../workspace/workspace.svelte";
  import { type Count, count } from "./count";

  const { workspace }: { workspace: Workspace } = $props();
  /** On a Mac, this takes the place of the window's own title bar. */
  const isMac = navigator.platform.startsWith("Mac");
  /** How long typing must pause before counting again. A long note takes a while. */
  const PAUSE = 200;
  const number = new Intl.NumberFormat();

  const buffer = $derived(workspace.pane.view ? null : workspace.pane.active);
  const parts = $derived.by(() => {
    if (!buffer) return [workspace.vault?.name ?? ""];
    const folders = buffer.path.split("/").slice(0, -1);
    return [...folders, title(buffer.path)];
  });
  const unsaved = $derived(buffer !== null && (buffer.conflict !== null || buffer.error !== null));
  let counted = $state.raw<Count | null>(null);
  let last: unknown = null;

  $effect(() => {
    const now = buffer;
    const text = now?.text;
    const look = () => {
      counted = text === undefined ? null : count(text);
    };
    if (last !== now) {
      last = now;
      look();
      return;
    }
    const timer = setTimeout(look, PAUSE);
    return () => clearTimeout(timer);
  });

  function say(amount: number, one: string, many = `${one}s`) {
    return `${number.format(amount)} ${amount === 1 ? one : many}`;
  }
</script>

<div class="bar" class:mac={isMac} data-tauri-drag-region>
  <p class="path" title={buffer?.path} data-tauri-drag-region>
    {#each parts as part, at (at)}
      {#if at > 0}<span class="step" aria-hidden="true">›</span>{/if}
      <span class={at === parts.length - 1 ? "name" : "folder"} data-tauri-drag-region>{part}</span>
    {/each}
    {#if unsaved}<span class="unsaved"><span class="dot"></span>Not saved</span>{/if}
  </p>
  <div class="count">
    {#if counted}
      <button popovertarget="count" aria-label="{say(counted.words, 'word')}. Show more">{say(counted.words, "word")}</button>
      <div id="count" popover="auto" role="group" aria-label="Word count">
        <p>{say(counted.words, "word")}</p>
        <p>{say(counted.characters, "character")}</p>
        <p>{say(counted.paragraphs, "paragraph")}</p>
      </div>
    {/if}
  </div>
</div>

<style>
  .bar {
    --end: 110px;
    display: grid;
    grid-column: 1 / -1;
    grid-template-columns: var(--end) minmax(0, 1fr) var(--end);
    align-items: center;
    height: 30px;
    border-bottom: 1px solid var(--line);
    background: var(--strip);
    color: var(--muted);
    cursor: default;
    user-select: none;
  }

  .path {
    display: flex;
    grid-column: 2;
    justify-content: center;
    margin: 0;
    white-space: nowrap;
  }

  .path > span {
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .folder {
    flex: 0 1000 auto;
    min-width: 12px;
  }

  .step {
    flex: none;
    padding: 0 6px;
  }

  .name {
    color: var(--ink);
  }

  .path > .unsaved {
    display: flex;
    flex: none;
    align-items: center;
    gap: 5px;
    padding-left: 10px;
    color: var(--danger);
  }

  .dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: currentColor;
  }

  .count {
    display: flex;
    justify-content: end;
    padding-right: 6px;
  }

  button {
    padding: 2px 8px;
    border-radius: var(--radius);
    font-size: 12px;
    white-space: nowrap;
  }

  button:hover {
    background: var(--hover);
    color: var(--ink);
  }

  [popover] {
    position: fixed;
    inset: 34px 8px auto auto;
    margin: 0;
    padding: 8px 12px;
    border: 1px solid var(--edge);
    border-radius: 10px;
    background: var(--popover);
    color: var(--ink);
    font-size: 13px;
  }

  [popover] p {
    margin: 2px 0;
  }
</style>
