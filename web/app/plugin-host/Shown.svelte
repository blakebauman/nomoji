<script lang="ts">
  import type { Show } from "@nomoji/plugin-api";
  import { untrack } from "svelte";

  /** Where a plugin shows something. */
  const { show }: { show: Show } = $props();
  let element: HTMLElement;

  $effect(() => {
    const now = show;
    const stop = untrack(() => now(element));
    return () => {
      stop?.();
      element.replaceChildren();
    };
  });
</script>

<div bind:this={element}></div>
