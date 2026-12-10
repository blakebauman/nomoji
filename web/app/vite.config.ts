import { svelte } from "@sveltejs/vite-plugin-svelte";
import { defineConfig } from "vitest/config";

export default defineConfig({
  plugins: [svelte()],
  // Tauri loads this exact URL, so fail rather than move to another port.
  server: { port: 1420, strictPort: true },
  // The page may load fonts only from files.
  build: { assetsInlineLimit: 0 },
  clearScreen: false,
  test: { exclude: ["e2e/**", "node_modules/**"] },
});
