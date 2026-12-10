import { commands, type SnippetInfo, type Settings_Serialize as Values } from "@nomoji/ipc";

export type { Values };

export const DEFAULTS: Values = {
  theme: "system",
  textSize: 15,
  lineWidth: 720,
  spellCheck: true,
};

/** How the open vault looks. */
export class Settings {
  values = $state.raw<Values>(DEFAULTS);
  /** The user's CSS files. */
  snippets = $state.raw<SnippetInfo[]>([]);
  /** The names of those that are on. */
  enabled = $state.raw<string[]>([]);
  #vault: string | null = null;
  #onError: (message: string) => void;

  constructor(onError: (message: string) => void) {
    this.#onError = onError;
  }

  /** Reads the settings of a vault that has just been opened. */
  async load(vault: string) {
    this.#vault = vault;
    this.enabled = readEnabled(vault);
    const result = await commands.settings();
    if (this.#vault !== vault) return;
    if (result.status === "ok") this.values = result.data;
    else this.#onError(result.error.message);
    await this.loadSnippets();
  }

  async loadSnippets() {
    const vault = this.#vault;
    if (vault === null) return;
    const result = await commands.snippets();
    if (this.#vault !== vault) return;
    if (result.status === "ok") this.snippets = result.data;
    else if (result.error.kind !== "noVault") this.#onError(result.error.message);
  }

  clear() {
    this.#vault = null;
    this.values = DEFAULTS;
    this.snippets = [];
    this.enabled = [];
  }

  async change(values: Partial<Values>) {
    this.values = { ...this.values, ...values };
    const result = await commands.saveSettings(this.values);
    if (result.status === "error") this.#onError(result.error.message);
  }

  /** A vault can come from someone else, so which are on is this computer's to say. */
  enable(name: string, on: boolean) {
    const others = this.enabled.filter((other) => other !== name);
    this.enabled = on ? [...others, name] : others;
    if (this.#vault === null) return;
    try {
      localStorage.setItem(keyFor(this.#vault), JSON.stringify(this.enabled));
    } catch (error) {
      this.#onError(error instanceof Error ? error.message : String(error));
    }
  }
}

function keyFor(vault: string) {
  return `snippets:${vault}`;
}

function readEnabled(vault: string): string[] {
  try {
    const kept: unknown = JSON.parse(localStorage.getItem(keyFor(vault)) ?? "[]");
    return Array.isArray(kept) ? kept.filter((name) => typeof name === "string") : [];
  } catch {
    return [];
  }
}
