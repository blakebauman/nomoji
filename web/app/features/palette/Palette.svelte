<script lang="ts">
  import { type Command, describe } from "../../workspace/commands.svelte";
  import Picker, { type Item } from "../../workspace/Picker.svelte";
  import type { Workspace } from "../../workspace/workspace.svelte";
  import { search } from "../quick-switcher/search";

  const { workspace }: { workspace: Workspace } = $props();
  let picker: Picker<Choice>;
  /** The ids of commands lately chosen here, newest first. */
  let lately: string[] = [];

  interface Choice extends Item {
    command: Command;
  }

  export function show() {
    picker.show();
  }

  function find(query: string): Choice[] {
    const byName = new Map(workspace.commands.available.map((command) => [command.name, command]));
    const names = [...byName.keys()];
    const age = (name: string) => {
      const at = lately.indexOf(byName.get(name)?.id ?? "");
      return at < 0 ? lately.length : at;
    };
    names.sort((a, b) => age(a) - age(b));
    return search(names, query, names.length).flatMap((name) => {
      const command = byName.get(name);
      if (!command) return [];
      const detail = command.shortcut ? describe(command.shortcut) : "";
      return [{ key: command.id, name, detail, command }];
    });
  }

  function choose({ command }: Choice) {
    lately = [command.id, ...lately.filter((id) => id !== command.id)];
    command.run();
  }
</script>

<Picker
  bind:this={picker}
  label="Commands"
  inputLabel="Find a command"
  listLabel="Commands"
  placeholder="Find a command"
  nothing="No command is called that."
  {find}
  onchoose={choose}
/>
