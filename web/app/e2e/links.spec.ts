import { readFile, rm, writeFile } from "node:fs/promises";
import { editor, expect, open, row, tab, test } from "./app";

const read = (path: string) => readFile(path, "utf8");

test("completes a link and follows it with the keyboard", async ({ page, vault }) => {
  await open(page, vault, {
    "a.md": "",
    "Work/Plan.md": "the plan",
    "Home/Plan.md": "",
    "Zoo.md": "",
  });
  await row(page, "a").click();
  await editor(page).click();
  await page.keyboard.type("See [[pl");
  const options = page.getByRole("option");
  await expect(options).toHaveText([/PlanHome/, /PlanWork/]);
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Enter");
  await expect(editor(page)).toHaveText("See [[Work/Plan]]");
  await page.keyboard.type(" and [[zo");
  await expect(options).toHaveText(["Zoo"]);
  await page.keyboard.press("Enter");
  await expect.poll(() => read(vault.file("a.md"))).toBe("See [[Work/Plan]] and [[Zoo]]");
  await page.keyboard.press("ControlOrMeta+Home");
  for (let i = 0; i < 8; i++) await page.keyboard.press("ArrowRight");
  await page.keyboard.press("ControlOrMeta+Enter");
  await expect(tab(page, "Plan")).toHaveAttribute("aria-selected", "true");
  await expect(editor(page)).toBeFocused();
});

test("clicking a link opens it at its heading", async ({ page, vault }) => {
  const filler = "line\n\n".repeat(200);
  await open(page, vault, {
    "a.md": "first\n\n[[b#Far away|go]] and [x](b.md)",
    "b.md": `${filler}## Far away\n\n${filler}`,
  });
  await row(page, "a").click();
  await editor(page).getByText("go", { exact: true }).click();
  await expect(tab(page, "b")).toHaveAttribute("aria-selected", "true");
  await expect(editor(page).getByText("Far away")).toBeInViewport();
  await tab(page, "a").click();
  await editor(page).getByText("x", { exact: true }).click();
  await expect(tab(page, "b")).toHaveAttribute("aria-selected", "true");
});

test("following a link to a missing note creates it", async ({ page, vault }) => {
  await open(page, vault, { "sub/a.md": "top\n\n[[New/Idea#x|idea]] [m](./near.md)" });
  await row(page, "sub").click();
  await row(page, "a").click();
  await editor(page).getByText("idea").click();
  await expect(tab(page, "Idea")).toHaveAttribute("aria-selected", "true");
  expect(await read(vault.file("New/Idea.md"))).toBe("");
  await tab(page, "a").click();
  await editor(page).getByText("m", { exact: true }).click();
  await expect(tab(page, "near")).toHaveAttribute("aria-selected", "true");
  expect(await read(vault.file("sub/near.md"))).toBe("");
});

async function rename(page: Parameters<typeof row>[0], from: string, to: string) {
  await row(page, from).focus();
  await page.keyboard.press("F2");
  await page.getByRole("textbox", { name: `New name for ${from}` }).fill(to);
  await page.keyboard.press("Enter");
}

test("renaming a note updates the links to it, even in open notes", async ({ page, vault }) => {
  await open(page, vault, { "a.md": "[[b]]", "b.md": "", "c.md": "[[b|x]] ![[b]]" });
  await row(page, "a").click();
  await editor(page).click();
  await page.keyboard.press("End");
  // Not saved yet when the rename starts.
  await page.keyboard.type(" more [[b]]");
  await page.keyboard.press("Escape");
  await rename(page, "b", "new");
  const dialog = page.getByRole("dialog");
  await expect(dialog).toContainText("breaks 4 links in 2 notes");
  await page.keyboard.press("Enter");
  await expect(row(page, "new")).toBeFocused();
  await expect.poll(() => read(vault.file("a.md"))).toBe("[[new]] more [[new]]");
  expect(await read(vault.file("c.md"))).toBe("[[new|x]] ![[new]]");
  await expect(editor(page)).toContainText("more");
  // The open note can still be edited.
  await editor(page).click();
  await page.keyboard.press("End");
  await page.keyboard.type("!");
  await expect.poll(() => read(vault.file("a.md"))).toBe("[[new]] more [[new]]!");
  const turn = (await vault.turns()).find(({ changes }) => changes.some((c) => c.op === "renamed"));
  expect(turn?.changes.map(({ op, path }) => `${op} ${path}`).sort()).toEqual([
    "modified a.md",
    "modified c.md",
    "renamed new.md",
  ]);
});

test("a rename can leave links alone or be cancelled", async ({ page, vault }) => {
  await open(page, vault, { "a.md": "[[b]]", "b.md": "" });
  await rename(page, "b", "c");
  await expect(page.getByRole("dialog")).toContainText("breaks 1 link in 1 note");
  await page.keyboard.press("Escape");
  await expect(row(page, "b")).toBeVisible();
  await rename(page, "b", "c");
  await page.getByRole("button", { name: "Don't update" }).click();
  await expect(row(page, "c")).toBeVisible();
  expect(await read(vault.file("a.md"))).toBe("[[b]]");
});

test("backlinks follow the active note and stay up to date", async ({ page, vault }) => {
  await open(page, vault, {
    "Blue Moon.md": "",
    "a.md": "one\n\nSee [[blue moon]] here",
    "b.md": "a blue moon rose",
  });
  await row(page, "Blue Moon").click();
  await page.keyboard.press("ControlOrMeta+Shift+B");
  const panel = page.getByRole("complementary", { name: "Backlinks" });
  await expect(panel.getByText("Linked mentions 1", { exact: true })).toBeVisible();
  await expect(panel.getByText("Unlinked mentions 1", { exact: true })).toBeVisible();
  await writeFile(vault.file("c.md"), "[[Blue Moon]]");
  await expect(panel.getByText("Linked mentions 2", { exact: true })).toBeVisible();
  await rm(vault.file("c.md"));
  await expect(panel.getByText("Linked mentions 1", { exact: true })).toBeVisible();
  await panel.getByRole("button", { name: "See [[blue moon]] here" }).click();
  await expect(tab(page, "a")).toHaveAttribute("aria-selected", "true");
  await expect(editor(page)).toBeFocused();
  await expect(panel.getByText("Linked mentions 0", { exact: true })).toBeVisible();
  await page.keyboard.press("ControlOrMeta+Shift+B");
  await expect(panel).toBeHidden();
});
