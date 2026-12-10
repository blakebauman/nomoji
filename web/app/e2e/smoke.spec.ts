import { expect, test } from "./app";

test("the window shows the version the core reports", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByRole("status")).toHaveText("NOMOJI 0.0.0");
});
