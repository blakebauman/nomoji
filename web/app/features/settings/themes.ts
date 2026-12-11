import type { Values } from "./settings.svelte";

export interface Theme {
  id: Values["theme"];
  name: string;
  /** Whether it is light or dark, unless the computer says. */
  scheme: "light" | "dark" | null;
}

/** The colors are in `themes.css`. */
export const THEMES: readonly Theme[] = [
  { id: "system", name: "As the computer is set", scheme: null },
  { id: "light", name: "Light", scheme: "light" },
  { id: "dark", name: "Dark", scheme: "dark" },
  { id: "cadmiumLight", name: "Cadmium Light", scheme: "light" },
  { id: "graphite", name: "Graphite", scheme: "light" },
  { id: "ulysses", name: "Ulysses", scheme: "light" },
  { id: "cadmiumDark", name: "Cadmium Dark", scheme: "dark" },
  { id: "materialDark", name: "Material Dark", scheme: "dark" },
  { id: "oneDark", name: "One Dark", scheme: "dark" },
];
