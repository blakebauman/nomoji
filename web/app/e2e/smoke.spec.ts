import { expect, test } from "@playwright/test";

test("the window shows what the app_info command returns", async ({ page }) => {
  await page.addInitScript(() => {
    Object.assign(window, {
      __TAURI_INTERNALS__: {
        invoke: async (command: string) => {
          if (command !== "app_info") throw new Error(`unexpected command ${command}`);
          return { name: "NOMOJI", version: "9.9.9" };
        },
      },
    });
  });
  await page.goto("/");
  await expect(page.getByRole("status")).toHaveText("NOMOJI 9.9.9");
});
