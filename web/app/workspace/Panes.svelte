<script lang="ts">
  import { arrange, type Divider, leastRoom, type Rect, resize } from "./layout";
  import PaneView from "./PaneView.svelte";
  import type { Pane, Workspace } from "./workspace.svelte";

  const { workspace }: { workspace: Workspace } = $props();
  const arranged = $derived(arrange(workspace.layout));
  const least = $derived(leastRoom(workspace.layout));
  let area: HTMLElement;

  /** How far an arrow key moves a divider. */
  const STEP = 0.02;

  function place({ left, top, width, height }: Rect): string {
    return `left:${left * 100}%;top:${top * 100}%;width:${width * 100}%;height:${height * 100}%`;
  }

  function move({ split, index }: Divider<Pane>, by: number) {
    workspace.layout = resize(workspace.layout, split, index, by);
  }

  function before({ split, index }: Divider<Pane>): number {
    return split.sizes.slice(0, index + 1).reduce((sum, size) => sum + size, 0);
  }

  function key(event: KeyboardEvent, divider: Divider<Pane>) {
    const [less, more] = divider.split.vertical
      ? ["ArrowUp", "ArrowDown"]
      : ["ArrowLeft", "ArrowRight"];
    if (event.key === less) move(divider, -STEP);
    else if (event.key === more) move(divider, STEP);
    else return;
    event.preventDefault();
  }

  function drag(event: PointerEvent, at: number) {
    const divider = arranged.dividers[at];
    const handle = event.currentTarget as HTMLElement;
    if (!divider || !handle.hasPointerCapture(event.pointerId)) return;
    const { within, split } = divider;
    const box = area.getBoundingClientRect();
    const to = split.vertical
      ? ((event.clientY - box.top) / box.height - within.top) / within.height
      : ((event.clientX - box.left) / box.width - within.left) / within.width;
    move(divider, to - before(divider));
  }
</script>

<main>
  <div class="area" style="min-width:{least.width}px;min-height:{least.height}px" bind:this={area}>
  {#each arranged.panes as { pane, rect } (pane.id)}
    <div
      class="place"
      class:right={rect.left > 0}
      class:below={rect.top > 0}
      style={place(rect)}
    >
      <PaneView {workspace} {pane} corner={rect.top === 0 && rect.left + rect.width > 0.999} />
    </div>
  {/each}
  {#each arranged.dividers as divider, at (at)}
    <!-- svelte-ignore a11y_no_noninteractive_element_interactions, a11y_no_noninteractive_tabindex -->
    <div
      class="divider"
      class:vertical={divider.split.vertical}
      role="separator"
      aria-label="Resize panes"
      aria-orientation={divider.split.vertical ? "horizontal" : "vertical"}
      aria-valuenow={Math.round(before(divider) * 100)}
      tabindex="0"
      style={place(divider.rect)}
      onkeydown={(event) => key(event, divider)}
      onpointerdown={(event) => {
        event.preventDefault();
        event.currentTarget.setPointerCapture(event.pointerId);
      }}
      onpointermove={(event) => drag(event, at)}
    ></div>
  {/each}
  </div>
</main>

<style>
  main {
    position: relative;
    min-width: 0;
    min-height: 0;
    margin: 0 6px 6px 0;
    /* For a window that became too small for them all. */
    overflow: auto;
    border: 1px solid var(--line);
    border-radius: var(--radius-box);
    background: var(--bg);
  }

  .area {
    position: relative;
    width: 100%;
    height: 100%;
    overflow: hidden;
  }

  .place {
    position: absolute;
  }

  .right {
    border-left: 1px solid var(--line);
  }

  .below {
    border-top: 1px solid var(--line);
  }

  .divider {
    position: absolute;
    z-index: 1;
    box-sizing: content-box;
    margin: 0 -3px;
    padding: 0 3px;
    cursor: col-resize;
    touch-action: none;
  }

  .divider.vertical {
    margin: -3px 0;
    padding: 3px 0;
    cursor: row-resize;
  }

  .divider:hover,
  .divider:focus-visible {
    background: var(--accent);
    outline: none;
  }
</style>
