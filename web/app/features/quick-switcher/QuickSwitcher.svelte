<script lang="ts">
  import { parent, title } from "../../workspace/paths";
  import Picker, { type Item } from "../../workspace/Picker.svelte";
  import type { Workspace } from "../../workspace/workspace.svelte";
  import { search } from "./search";

  const LIMIT = 50;

  const { workspace }: { workspace: Workspace } = $props();
  let picker: Picker<Note>;

  interface Note extends Item {
    path: string;
    isNew: boolean;
  }

  export function show() {
    picker.show();
  }

  function find(query: string): Note[] {
    // Open notes first.
    const tabs = workspace.tabs.map((tab) => tab.path);
    const opened = new Set(tabs);
    const files = workspace.entries.filter((entry) => !entry.folder && !opened.has(entry.path));
    const paths = [...tabs, ...files.map((entry) => entry.path)];
    const found = search(paths, query, LIMIT).map((path): Note => {
      return { key: path, path, name: title(path), detail: parent(path), label: path, isNew: false };
    });
    const name = query.trim();
    const path = `${name}.md`;
    if (name && !paths.some((other) => other.toLowerCase() === path.toLowerCase())) {
      found.push({ key: " new", path, name: `Create “${name}”`, isNew: true });
    }
    return found;
  }

  async function choose({ path, isNew }: Note) {
    if (isNew) await workspace.createNoteAt(path);
    else await workspace.openNote(path);
    await workspace.focusEditor();
  }
</script>

<Picker
  bind:this={picker}
  label="Go to note"
  inputLabel="Find a note"
  listLabel="Notes"
  placeholder="Find or create a note"
  nothing="No notes yet. Type a name to create one."
  {find}
  onchoose={choose}
/>
