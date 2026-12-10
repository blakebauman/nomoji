<script lang="ts">
  import { basename, join, parent } from "../../workspace/paths";
  import Picker, { type Item } from "../../workspace/Picker.svelte";
  import type { Workspace } from "../../workspace/workspace.svelte";
  import { search } from "../quick-switcher/search";

  const LIMIT = 50;

  const { workspace }: { workspace: Workspace } = $props();
  let picker: Picker<Item>;

  /** Asks which folder to move the active note to. */
  export function show() {
    picker.show();
  }

  function find(query: string): Item[] {
    const from = parent(workspace.activePath ?? "");
    const folders = workspace.entries.filter(({ folder, path }) => folder && path !== from);
    const found = search(folders.map(({ path }) => path), query, LIMIT);
    const items = found.map((path) => ({ key: path, name: path }));
    if (from !== "" && !query.trim()) items.unshift({ key: "", name: "The top of the vault" });
    return items;
  }

  async function choose({ key }: Item) {
    const path = workspace.activePath;
    if (path !== null) await workspace.move(path, join(key, basename(path)));
    await workspace.focusEditor();
  }
</script>

<Picker
  bind:this={picker}
  label="Move note"
  inputLabel="Find a folder"
  listLabel="Folders"
  placeholder="Find a folder to move it to"
  nothing="No other folder is called that."
  {find}
  onchoose={choose}
/>
