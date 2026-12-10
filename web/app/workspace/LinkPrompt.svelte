<script lang="ts">
  import { title } from "./paths";
  import type { LinkPrompt } from "./workspace.svelte";

  const { prompt }: { prompt: LinkPrompt } = $props();
  let dialog: HTMLDialogElement;

  $effect(() => dialog.showModal());

  const links = $derived(prompt.links === 1 ? "1 link" : `${prompt.links} links`);
  const notes = $derived(prompt.notes === 1 ? "1 note" : `${prompt.notes} notes`);
</script>

<dialog bind:this={dialog} aria-labelledby="link-prompt" oncancel={() => prompt.answer(null)}>
  <p id="link-prompt">
    Moving “{title(prompt.from)}” breaks {links} in {notes}. Update {prompt.links === 1 ? "it" : "them"}?
  </p>
  <div>
    <button onclick={() => prompt.answer(null)}>Cancel</button>
    <button onclick={() => prompt.answer(false)}>Don't update</button>
    <!-- svelte-ignore a11y_autofocus -->
    <button class="main" autofocus onclick={() => prompt.answer(true)}>Update links</button>
  </div>
</dialog>

<style>
  dialog {
    width: min(400px, calc(100vw - 32px));
    padding: 18px;
    border: 1px solid var(--line);
    border-radius: 10px;
    background: var(--popover);
    color: var(--ink);
    box-shadow: 0 8px 30px oklch(0 0 0 / 0.18);
  }

  dialog::backdrop {
    background: oklch(0 0 0 / 0.15);
  }

  p {
    margin: 0 0 16px;
    font-size: 14px;
    overflow-wrap: anywhere;
  }

  div {
    display: flex;
    flex-wrap: wrap;
    justify-content: end;
    gap: 8px;
  }

  button {
    padding: 5px 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
  }

  button:hover {
    background: var(--hover);
  }

  button:focus-visible {
    outline-offset: 1px;
  }

  .main {
    border-color: var(--accent);
    background: var(--accent);
    color: var(--on-accent);
  }

  .main:hover {
    background: var(--accent-hover);
  }
</style>
