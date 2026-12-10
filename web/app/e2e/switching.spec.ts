import { basename } from "node:path";
import { editor, expect, open, row, tab, test } from "./app";

test("finds and opens a note from the keyboard", async ({ page, vault }) => {
  await open(page, vault, { "Work/Atlas.md": "maps", "Beta.md": "b", "Gamma.md": "g" });
  await page.keyboard.press("ControlOrMeta+p");
  const find = page.getByRole("combobox", { name: "Find a note" });
  await expect(find).toBeFocused();
  await expect(page.getByRole("option")).toHaveCount(3);
  await page.keyboard.press("ArrowUp");
  await expect(page.getByRole("option").last()).toHaveAttribute("aria-selected", "true");
  await page.keyboard.type("nothing like it");
  await expect(page.getByText("No notes match.")).toBeVisible();
  await find.fill("work atl");
  await expect(page.getByRole("option")).toHaveCount(1);
  await page.keyboard.press("Enter");

  await expect(find).toBeHidden();
  await expect(tab(page, "Atlas")).toHaveAttribute("aria-selected", "true");
  await expect(editor(page)).toBeFocused();
});

test("Escape closes the switcher and changes nothing", async ({ page, vault }) => {
  await open(page, vault, { "a.md": "a" });
  await row(page, "a").click();
  await expect(editor(page)).toBeFocused();
  await page.keyboard.press("ControlOrMeta+p");
  await expect(page.getByRole("combobox", { name: "Find a note" })).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(editor(page)).toBeFocused();
});

test("switching vaults saves first, and a recent vault opens again", async ({ page, vault }) => {
  await open(page, vault, { "a.md": "" });
  await row(page, "a").click();
  await expect(editor(page)).toBeFocused();
  await page.keyboard.type("typed");
  await page.getByRole("button", { name: "Switch vault" }).click();
  await expect(page.getByRole("heading", { name: "Open a vault" })).toBeVisible();

  await page.getByRole("button", { name: basename(vault.path) }).click();
  await row(page, "a").click();
  await expect(editor(page)).toHaveText("typed");
  expect(await vault.turns()).toMatchObject([
    { actor: "human:local", state: "completed", changes: [{ op: "modified", path: "a.md" }] },
  ]);
});
