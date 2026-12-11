import { writeFile } from "node:fs/promises";
import { editor, expect, open, row, tab, test } from "./app";

test("the top of the window says which note it is, and how long", async ({ page, vault }) => {
  await open(page, vault, { "Folder/a.md": "one two\n\nthree", "b.md": "x" });
  await row(page, "Folder").click();
  await row(page, "a").click();
  await expect(page.getByTitle("Folder/a.md").getByText("Folder")).toBeVisible();
  const count = page.getByRole("button", { name: /Show more$/ });
  await expect(count).toHaveText("3 words");
  await editor(page).focus();
  await page.keyboard.type("new ");
  await expect(count).toHaveText("4 words");
  await count.click();
  const all = page.getByRole("group", { name: "Word count" });
  await expect(all.getByText("2 paragraphs")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(all).toBeHidden();
  await page.keyboard.press("ControlOrMeta+,");
  await expect(count).toBeHidden();
});

test("a note that can't be saved is marked", async ({ page, vault }) => {
  await open(page, vault, { "a.md": "one" });
  await row(page, "a").click();
  await expect(tab(page, "a")).toBeVisible();
  await editor(page).focus();
  await page.keyboard.type("mine ");
  await writeFile(vault.file("a.md"), "theirs");
  await expect(page.getByRole("alert")).toContainText("Another program changed this note");
  await expect(page.getByText("Not saved", { exact: true })).toBeVisible();
  await page.getByRole("button", { name: "Keep my version" }).click();
  await expect(page.getByText("Not saved", { exact: true })).toBeHidden();
});
