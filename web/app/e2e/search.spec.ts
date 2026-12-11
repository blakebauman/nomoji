import { editor, expect, open, row, tab, test } from "./app";

const files = {
  "Apple.md": "A fruit. #food/fresh",
  "Work/Plan.md": "top\n\nBuy apples quickly. #food",
  "Work/Fox.md": "The quick brown fox",
};

test("searches with each operator", async ({ page, vault }) => {
  await open(page, vault, files);
  await page.keyboard.press("ControlOrMeta+Shift+F");
  const input = page.getByRole("searchbox", { name: "Search notes" });
  await expect(input).toBeFocused();
  const pane = page.getByRole("tabpanel", { name: "Search" });
  const status = pane.getByRole("status");
  for (const [query, notes] of [
    ["quick", ["Plan", "Fox"]],
    ['"quick brown"', ["Fox"]],
    ["quick -fox", ["Plan"]],
    ["tag:food", ["Apple", "Plan"]],
    ["path:work tag:food", ["Plan"]],
    ["file:fox", ["Fox"]],
  ] as const) {
    await input.fill(query);
    await expect(status).toHaveText(notes.length === 1 ? "1 note" : `${notes.length} notes`);
    for (const note of notes) {
      await expect(pane.getByRole("button", { name: new RegExp(`^${note}`) })).toBeVisible();
    }
  }
  await input.fill("nothing like this");
  await expect(status).toHaveText("No notes match.");
});

test("opens a result with the keyboard, and finds what was just typed", async ({ page, vault }) => {
  await open(page, vault, files);
  await page.keyboard.press("ControlOrMeta+Shift+F");
  await page.keyboard.type("appl -fruit");
  await expect(page.getByRole("button", { name: /Buy apples/ })).toBeVisible();
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Enter");
  await expect(tab(page, "Plan")).toHaveAttribute("aria-selected", "true");
  await expect(editor(page)).toBeFocused();
  await page.keyboard.type("Zebras and ");
  await page.keyboard.press("ControlOrMeta+Shift+F");
  await page.keyboard.type("zebra");
  await expect(page.getByRole("button", { name: /Zebras and Buy apples/ })).toBeVisible();
});

test("choosing a tag finds its notes", async ({ page, vault }) => {
  await open(page, vault, files);
  await page.getByRole("tab", { name: "Tags" }).click();
  const tags = page.getByRole("list", { name: "Tags" });
  await expect(tags.getByRole("button")).toHaveText([/#food\s*1/, /#food\/fresh\s*1/]);
  await tags.getByRole("button", { name: "#food/fresh" }).click();
  await expect(page.getByRole("searchbox")).toHaveValue("tag:food/fresh");
  await expect(page.getByRole("status").filter({ hasText: "1 note" })).toBeVisible();
  await page.getByRole("tab", { name: "Files" }).click();
  await expect(row(page, "Apple")).toBeVisible();
});
