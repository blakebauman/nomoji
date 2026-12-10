import { access, mkdir, writeFile } from "node:fs/promises";
import { expect, row, test } from "./app";

test("a folder with a lot of files opens only once confirmed", async ({ page, vault }) => {
  for (let index = 0; index < 30; index++) await writeFile(vault.file(`${index}.md`), "");
  await page.goto("/");
  await page.getByRole("button", { name: "Choose folder" }).click();
  await expect(page.getByRole("heading", { name: /has a lot of files/ })).toBeVisible();
  await expect(access(vault.file(".nomoji"))).rejects.toThrow();

  await page.getByRole("button", { name: "Open anyway" }).click();
  await expect(row(page, "0")).toBeVisible();
});

test("opening shows its progress and can be cancelled", async ({ page, vault }) => {
  await mkdir(vault.file("Notes"));
  await page.goto("/");
  // Opening a small folder is too fast to see, so hold it until it is cancelled.
  await page.evaluate(() => {
    const real = Reflect.get(window, "__coreInvoke");
    let cancel = () => {};
    Object.assign(window, {
      __coreInvoke(cmd: string, args: unknown) {
        if (cmd === "cancel_open") cancel();
        if (cmd !== "open_vault") return real(cmd, args);
        return new Promise((resolve) => {
          cancel = () => resolve({ error: { kind: "cancelled", message: "cancelled" } });
        });
      },
    });
  });
  await page.getByRole("button", { name: "Choose folder" }).click();
  await expect(page.getByText("Looking through the folder")).toBeVisible();
  await page.evaluate(() =>
    Reflect.get(window, "__coreEvent")("open-progress", { done: 1200, total: 4000 }),
  );
  await expect(page.getByText(/1.?200 of 4.?000 files checked/)).toBeVisible();
  await expect(page.getByRole("progressbar")).toHaveAttribute("value", "1200");

  await page.getByRole("button", { name: "Cancel" }).click();
  await expect(page.getByRole("button", { name: "Choose folder" })).toBeVisible();
  await expect(page.getByRole("alert")).toBeHidden();
});
