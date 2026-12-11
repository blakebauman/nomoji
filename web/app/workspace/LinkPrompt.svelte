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
    <button class="button" onclick={() => prompt.answer(null)}>Cancel</button>
    <button class="button" onclick={() => prompt.answer(false)}>Don't update</button>
    <!-- svelte-ignore a11y_autofocus -->
    <button class="button main" autofocus onclick={() => prompt.answer(true)}>Update {prompt.links === 1 ? "link" : "links"}</button>
  </div>
</dialog>

<style>
  dialog {
    width: min(400px, calc(100vw - 32px));
    padding: 22px;
    border: 1px solid var(--line);
    border-radius: var(--radius-dialog);
    background: var(--popover);
    color: var(--ink);
    box-shadow: var(--shadow-dialog);
  }

  dialog::backdrop {
    background: oklch(0 0 0 / 0.3);
    backdrop-filter: blur(4px);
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
</style>
