<script lang="ts" module>
  export interface MenuItem {
    name: string;
    /** Such as its shortcut. */
    detail?: string;
    /** Tells it from another of the same name. */
    place?: string;
    /** Whether it deletes something. */
    danger?: boolean;
    /** Whether it is of a note that is not saved. */
    unsaved?: boolean;
    run: () => unknown;
  }
</script>

<script lang="ts">
  import { tick } from "svelte";

  const { label, onclosed }: { label?: string; onclosed?: () => void } = $props();
  let menu: HTMLElement;
  let items = $state.raw<MenuItem[]>([]);
  let goBack: () => void = () => {};
  /** What was pressed to close it. */
  let pressed: Node | null = null;

  /** Opens at a point in the window. `back` puts the keyboard where it was, if not where it is. */
  export async function open(x: number, y: number, what: MenuItem[], back?: () => void) {
    const { activeElement } = document;
    items = what;
    goBack = back ?? (() => activeElement instanceof HTMLElement && activeElement.focus());
    await tick();
    menu.showPopover();
    menu.style.left = `${Math.max(8, Math.min(x, innerWidth - menu.offsetWidth - 8))}px`;
    menu.style.top = `${Math.max(8, Math.min(y, innerHeight - menu.offsetHeight - 8))}px`;
    menu.querySelector("button")?.focus();
  }

  function close() {
    menu.hidePopover();
    goBack();
  }

  function pressOutside(event: PointerEvent) {
    pressed = null;
    if (!(event.target instanceof Node) || !isOpen() || menu.contains(event.target)) return;
    pressed = event.target;
    menu.hidePopover();
    // Unless what was pressed takes the keyboard.
    setTimeout(() => {
      if (document.activeElement === document.body) goBack();
    });
  }

  const isOpen = () => menu?.matches(":popover-open");

  /** Whether the press on this has just closed it. */
  export function closedBy(element: Element): boolean {
    return pressed !== null && element.contains(pressed);
  }

  function key(event: KeyboardEvent) {
    // Its keys are not for what is behind it.
    event.stopPropagation();
    const buttons = [...menu.querySelectorAll("button")];
    const at = buttons.findIndex((button) => button === document.activeElement);
    const go = (to: number) => buttons[(to + buttons.length) % buttons.length]?.focus();
    if (event.key === "Escape" || event.key === "Tab") close();
    else if (event.key === "ArrowDown") go(at + 1);
    else if (event.key === "ArrowUp") go(at - 1);
    else if (event.key === "Home") go(0);
    else if (event.key === "End") go(-1);
    else return;
    event.preventDefault();
  }

  function choose(item: MenuItem) {
    close();
    item.run();
  }
</script>

<svelte:window onpointerdown={pressOutside} onblur={() => isOpen() && close()} />

<!-- Where the menu opens as the button is pressed, WebKit takes its release for a click outside, and
     would close a menu that closes by itself. -->
<div class="menu" role="menu" tabindex="-1" aria-label={label} popover="manual" bind:this={menu} onkeydown={key} ontoggle={(event) => event.newState === "closed" && onclosed?.()}>
  {#each items as item (item)}
    <button role="menuitem" tabindex="-1" aria-label={[item.name, item.place, item.unsaved && "not saved"].filter(Boolean).join(", ")} class:danger={item.danger} onclick={() => choose(item)}>
      <span>{item.name}</span>
      {#if item.unsaved}<i aria-hidden="true"></i>{/if}
      {#if item.detail || item.place}<kbd aria-hidden="true">{item.detail || item.place}</kbd>{/if}
    </button>
  {/each}
</div>

<style>
  .menu {
    position: fixed;
    inset: auto;
    z-index: var(--layer-menu);
    min-width: 160px;
    max-height: calc(100vh - 16px);
    margin: 0;
    padding: 6px;
    overflow-y: auto;
    border: 1px solid var(--line);
    border-radius: var(--radius-popup);
    background: var(--popover);
    color: var(--ink);
    box-shadow: var(--shadow-menu);
  }

  button {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    max-width: 300px;
    padding: 6px 10px;
    border-radius: var(--radius);
    text-align: left;
  }

  button:hover,
  button:focus-visible {
    background: var(--hover);
  }

  .danger {
    color: var(--danger);
  }

  span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  kbd {
    margin-left: auto;
    padding-left: 16px;
    color: var(--muted);
    font: inherit;
  }

  i {
    flex: none;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--danger);
    forced-color-adjust: none;
  }

  @media (forced-colors: active) {
    i {
      background: CanvasText;
    }
  }
</style>
