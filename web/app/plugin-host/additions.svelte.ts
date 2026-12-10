import { untrack } from "svelte";

/** Something that a plugin added. */
export interface Added<T> {
  key: string;
  /** The plugin's id. */
  plugin: string;
  item: T;
}

let next = 1;

/** Everything of one kind that plugins added. */
export class Additions<T> {
  all = $state.raw<Added<T>[]>([]);

  /** Returns a way to take it back. */
  add(plugin: string, item: T): () => void {
    const key = `${plugin}-${next++}`;
    this.all = [...untrack(() => this.all), { key, plugin, item }];
    return () => {
      this.all = untrack(() => this.all).filter((other) => other.key !== key);
    };
  }
}

/** Some text at the bottom of the window. */
export class StatusText {
  text = $state("");

  constructor(
    text: string,
    readonly run: (() => unknown) | undefined,
  ) {
    this.text = text;
  }
}
