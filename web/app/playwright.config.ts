import { defineConfig, devices } from "@playwright/test";

export default defineConfig({
  testDir: "e2e",
  globalSetup: "./e2e/build-bridge.ts",
  forbidOnly: !!process.env.CI,
  use: { baseURL: "http://localhost:1420", trace: process.env.CI ? "retain-on-failure" : "off" },
  projects: [
    { name: "chromium", use: devices["Desktop Chrome"] },
    // What the app runs in on a Mac.
    ...(process.platform === "darwin" ? [{ name: "webkit", use: devices["Desktop Safari"] }] : []),
  ],
  webServer: {
    command: "pnpm dev",
    url: "http://localhost:1420",
    reuseExistingServer: !process.env.CI,
  },
});
