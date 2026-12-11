<script lang="ts" module>
  /** Something to choose. */
  export interface Item {
    /** Tells it apart from the others. */
    key: string;
    name: string;
    /** Shown after the name. */
    detail?: string;
    /** What to call it, if not by its name. */
    label?: string;
  }
</script>

<script lang="ts" generics="T extends Item">
  import { flushSync, tick } from "svelte";

  /** A list that comes up over everything else, to choose from by typing. */
  const {
    label,
    inputLabel,
    listLabel,
    placeholder,
    nothing,
    find,
    onchoose,
  }: {
    label: string;
    inputLabel: string;
    listLabel: string;
    placeholder: string;
    /** Says that there is nothing to choose. */
    nothing: string;
    /** What matches, best first. */
    find: (query: string) => T[];
    onchoose: (item: T) => unknown;
  } = $props();

  const id = $props.id();
  let dialog: HTMLDialogElement;
  let list = $state<HTMLElement>();
  let open = $state(false);
  let query = $state("");
  let selected = $state(0);
  const items = $derived(open ? find(query) : []);

  export function show() {
    // The input must be there for the dialog to focus it.
    flushSync(() => {
      query = "";
      selected = 0;
      open = true;
    });
    dialog.showModal();
  }

  function choose(item: T | undefined) {
    if (!item) return;
    dialog.close();
    onchoose(item);
  }

  async function keydown(event: KeyboardEvent) {
    if (event.isComposing) return;
    const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
    if (event.key === "Enter") {
      choose(items[selected]);
    } else if (step && items.length) {
      selected = (selected + step + items.length) % items.length;
      await tick();
      list?.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: "nearest" });
    } else if (!step) {
      return;
    }
    event.preventDefault();
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<dialog
  bind:this={dialog}
  aria-label={label}
  onclose={() => {
    // This comes late, when it may be open again.
    open = dialog.open;
  }}
  onpointerdown={(event) => event.target === dialog && dialog.close()}
>
  {#if open}
    <div class="content">
      <input
        type="text"
        role="combobox"
        aria-label={inputLabel}
        aria-expanded="true"
        aria-controls="{id}-list"
        aria-activedescendant={items.length ? `${id}-${selected}` : undefined}
        {placeholder}
        autocomplete="off"
        spellcheck="false"
        bind:value={query}
        oninput={() => (selected = 0)}
        onkeydown={keydown}
      />
      <ul id="{id}-list" role="listbox" aria-label={listLabel} bind:this={list}>
        {#each items as item, index (item.key)}
          <li
            id="{id}-{index}"
            role="option"
            aria-selected={index === selected}
            aria-label={item.label}
            onpointermove={() => (selected = index)}
            onclick={() => choose(item)}
            onkeydown={() => {}}
          >
            <span>{item.name}</span>
            {#if item.detail}<span class="detail">{item.detail}</span>{/if}
          </li>
        {/each}
      </ul>
      {#if !items.length}
        <p role="status">{nothing}</p>
      {/if}
    </div>
  {/if}
</dialog>

<style>
  dialog {
    width: min(520px, calc(100vw - 32px));
    margin: 12vh auto auto;
    padding: 0;
    overflow: hidden;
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

  input {
    width: 100%;
    padding: 14px 20px;
    border: 0;
    outline: 0;
    background: none;
    font-size: 15px;
  }

  input::placeholder {
    color: var(--muted);
  }

  ul {
    max-height: min(400px, 60vh);
    margin: 0;
    padding: 6px;
    overflow-y: auto;
    border-top: 1px solid var(--line);
    list-style: none;
  }

  ul:empty {
    display: none;
  }

  li {
    display: flex;
    align-items: baseline;
    gap: 10px;
    padding: 6px 14px;
    border-radius: var(--radius-popup);
  }

  [aria-selected="true"] {
    background: var(--selected);
  }

  span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .detail {
    flex: 1 1000 auto;
    min-width: 0;
    color: var(--muted);
    text-align: right;
  }

  p {
    margin: 0;
    padding: 4px 20px 16px;
    color: var(--muted);
  }
</style>
