import { untrack } from "svelte";

/** Something the user can do. */
export interface Command {
  id: string;
  /** What the palette calls it. */
  name: string;
  /** Such as `Mod+Shift+F`, where `Mod` is Command on a Mac and Control elsewhere. */
  shortcut?: string;
  /** Others that do the same. */
  also?: string[];
  /** Whether the palette leaves it out. */
  hidden?: boolean;
  /** Whether it can be done now. Always, if not given. */
  when?: () => boolean;
  run: () => unknown;
  /** Whether a plugin added it. The app's own shortcuts come first. */
  added?: boolean;
}

export const isMac = typeof navigator !== "undefined" && navigator.platform.startsWith("Mac");

/** Keys that are written differently while Shift is down. */
const CODES: Record<string, string> = {
  "\\": "Backslash",
  ",": "Comma",
  "[": "BracketLeft",
  "]": "BracketRight",
};

/** Whether `event` is `shortcut` being pressed. */
export function matches(shortcut: string, event: KeyboardEvent, mac = isMac): boolean {
  const parts = shortcut.split("+");
  const key = parts.pop() ?? "";
  const mod = parts.includes("Mod");
  return (
    event.metaKey === (mod && mac) &&
    event.ctrlKey === (parts.includes("Ctrl") || (mod && !mac)) &&
    event.altKey === parts.includes("Alt") &&
    event.shiftKey === parts.includes("Shift") &&
    (event.key.toLowerCase() === key.toLowerCase() || event.code === CODES[key])
  );
}

const NAMES: Record<string, string> = { ArrowLeft: "←", ArrowRight: "→" };
const SYMBOLS = { Ctrl: "⌃", Alt: "⌥", Shift: "⇧", Mod: "⌘" };

/** A shortcut as the user's computer writes it. */
export function describe(shortcut: string, mac = isMac): string {
  const parts = shortcut.split("+");
  const last = parts.pop() ?? "";
  const key = NAMES[last] ?? last;
  if (!mac) return [...parts.map((part) => (part === "Mod" ? "Ctrl" : part)), key].join("+");
  const symbols = Object.entries(SYMBOLS).filter(([part]) => parts.includes(part));
  return symbols.map(([, symbol]) => symbol).join("") + key;
}

/** Every command there is. Features add theirs while they are on screen. */
export class Commands {
  #all = $state.raw<Command[]>([]);

  /** Returns a way to take them out again. */
  register(commands: Command[]): () => void {
    this.#all = [...untrack(() => this.#all), ...commands];
    return () => {
      this.#all = untrack(() => this.#all).filter((command) => !commands.includes(command));
    };
  }

  get #possible(): Command[] {
    return this.#all.filter(({ when }) => when?.() ?? true);
  }

  /** Does something by its id, if it can be done now. */
  run(id: string) {
    return this.#possible.find((command) => command.id === id)?.run();
  }

  /** Those that can be done now, by name. */
  get available(): Command[] {
    return this.#possible
      .filter(({ hidden }) => !hidden)
      .sort((a, b) => a.name.localeCompare(b.name));
  }

  /** Does what a key is for. Returns whether it is for anything. */
  press(event: KeyboardEvent): boolean {
    const all = this.#possible.filter(({ shortcut, also = [] }) =>
      [...(shortcut === undefined ? [] : [shortcut]), ...also].some((one) => matches(one, event)),
    );
    const pressed = all.find(({ added }) => !added) ?? all[0];
    pressed?.run();
    return pressed !== undefined;
  }
}
