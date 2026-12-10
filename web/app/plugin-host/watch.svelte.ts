import { untrack } from "svelte";
import type { Workspace } from "../workspace/workspace.svelte";

/** Calls `listener` when another note becomes the active one, or its path or text changes. */
export function watchNotes(workspace: Workspace, listener: () => void): () => void {
  return $effect.root(() => {
    $effect(() => {
      const note = workspace.active;
      void note?.path;
      void note?.text;
      untrack(listener);
    });
  });
}
