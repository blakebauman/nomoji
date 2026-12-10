<script lang="ts">
  import { createEditor } from "@nomoji/editor";
  import { commands } from "@nomoji/ipc";
  import { untrack } from "svelte";
  import { actorName } from "../features/turn-timeline/turn";
  import type { Buffer } from "./buffer.svelte";
  import { title } from "./paths";
  import type { Workspace } from "./workspace.svelte";

  const { workspace, buffer }: { workspace: Workspace; buffer: Buffer } = $props();
  const active = $derived(workspace.active === buffer && workspace.viewing === null);
  let highlighted = false;
  let parent: HTMLElement;
  let view = $state.raw<ReturnType<typeof createEditor>>();

  // Shows what agents wrote until it has been reviewed.
  $effect(() => {
    const any = workspace.unreviewed.length > 0;
    const { path } = buffer;
    if (!view || (!any && !highlighted)) return;
    highlighted = any;
    const editor = view;
    let current = true;
    const found = any ? commands.highlights(path) : Promise.resolve(null);
    found.then((result) => {
      // While there are unsaved edits, the lines on disk are not the ones in the editor. Saving
      // them brings this back here.
      if (!current || (any && buffer.dirty)) return;
      if (result?.status === "error") return;
      editor.highlight(
        (result?.data ?? []).flatMap(({ actor, lines }) =>
          lines.map(([from, to]) => ({ from, to, label: `Written by ${actorName(actor)}, not reviewed yet` })),
        ),
      );
    });
    return () => {
      current = false;
    };
  });

  $effect(() => {
    const editor = untrack(() =>
      createEditor({
        parent,
        doc: buffer.text,
        label: "Note",
        onChange: (text) => buffer.edit(text),
        onFollow: (link) => workspace.followLink(buffer.path, link),
        suggest: (query) => workspace.suggestLinks(query),
      }),
    );
    view = editor;
    buffer.onReplace = (text) => editor.replace(text);
    const stop = workspace.onFocusEditor((line) => {
      if (!active) return;
      if (line === undefined) editor.focus();
      else editor.reveal(line);
    });
    return () => {
      stop();
      editor.destroy();
    };
  });
</script>

<div
  class="panel"
  role="tabpanel"
  id="note-{buffer.id}"
  aria-label={title(buffer.path)}
  hidden={!active}
>
  {#if buffer.conflict !== null}
    <div class="banner" role="alert">
      {#if buffer.conflict === "deleted"}
        <p>
          {#if buffer.restored}
            NOMOJI closed with unsaved changes to this note, which is no longer on disk.
          {:else}
            Another program deleted this note while you were editing it.
          {/if}
        </p>
        <button onclick={() => buffer.keepMine()}>Keep my version</button>
        <button onclick={() => buffer.useDisk()}>Discard my version</button>
      {:else}
        <p>
          {#if buffer.restored}
            NOMOJI closed with unsaved changes to this note.
          {:else}
            Another program changed this note while you were editing it.
          {/if}
        </p>
        <button onclick={() => buffer.keepMine()}>Keep my version</button>
        <button onclick={() => buffer.useDisk()}>Use the version on disk</button>
      {/if}
    </div>
  {:else if buffer.error !== null}
    <div class="banner" role="alert">
      <p>Couldn't save this note: {buffer.error}</p>
      <button onclick={() => buffer.flush()}>Try again</button>
    </div>
  {/if}
  <div class="editor" bind:this={parent}></div>
</div>

<style>
  .panel {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
  }

  .panel[hidden] {
    display: none;
  }

  .editor {
    flex: 1;
    min-height: 0;
  }

  .banner {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    padding: 10px 16px;
    border-bottom: 1px solid var(--line);
    background: var(--selected);
  }

  p {
    flex: 1 1 220px;
    margin: 0;
  }

  button {
    padding: 4px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--bg);
  }

  button:hover {
    background: var(--hover);
  }

  button:focus-visible {
    outline-offset: 1px;
  }
</style>
