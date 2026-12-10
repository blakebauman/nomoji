<script lang="ts">
  import { createEditor } from "@nomoji/editor";
  import { commands } from "@nomoji/ipc";
  import { untrack } from "svelte";
  import { actorName } from "../features/turn-timeline/turn";
  import type { Buffer } from "./buffer.svelte";
  import { createHost } from "./host";
  import { title } from "./paths";
  import type { Pane, Workspace } from "./workspace.svelte";

  const { workspace, pane, buffer }: { workspace: Workspace; pane: Pane; buffer: Buffer } = $props();
  const active = $derived(pane.active === buffer && pane.view === null);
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
    const replace = (text: string) => editor.replace(text);
    const editor = untrack(() =>
      createEditor({
        parent,
        doc: buffer.text,
        label: "Note",
        spellCheck: () => workspace.settings.values.spellCheck,
        onChange: (text) => buffer.edit(text, replace),
        host: createHost(workspace, () => buffer.path),
        suggest: (query) => workspace.suggestLinks(query),
      }),
    );
    view = editor;
    const unsubscribe = buffer.onText(replace);
    const stop = workspace.onFocusEditor((line) => {
      if (!active || workspace.pane !== pane) return;
      if (line === undefined) editor.focus();
      else editor.reveal(line);
    });
    const stopFormat = workspace.onFormat((format) => {
      if (active && workspace.pane === pane) editor.format(format);
    });
    return () => {
      stop();
      stopFormat();
      unsubscribe();
      editor.destroy();
    };
  });

  $effect(() => {
    void workspace.settings.values;
    // Embeds can be of any file.
    void workspace.indexVersion;
    void workspace.entries;
    void workspace.plugins.drawers.all;
    view?.refresh();
  });

  $effect(() => {
    view?.show({ ...workspace.modes });
  });

  let processors = untrack(() => workspace.plugins.processors.all);
  $effect(() => {
    const now = workspace.plugins.processors.all;
    if (now !== processors) view?.redraw();
    processors = now;
  });

  $effect(() => {
    view?.extend(workspace.plugins.extensions.all.map(({ item }) => item));
  });
</script>

<div
  class="panel"
  role="tabpanel"
  id="note-{pane.id}-{buffer.id}"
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
