import { mkdir, readFile, rm, stat, writeFile } from "node:fs/promises";
import type { Page } from "@playwright/test";
import { expect, type TestVault, test } from "./app";

const row = (page: Page, name: string) => page.getByRole("treeitem", { name, exact: true });
const tab = (page: Page, name: string) => page.getByRole("tab", { name, exact: true });

/** Opens a vault holding `files`, by path and content. */
async function open(page: Page, vault: TestVault, files: Record<string, string> = {}) {
  for (const [name, content] of Object.entries(files)) {
    await mkdir(vault.file(`${name}/..`), { recursive: true });
    await writeFile(vault.file(name), content);
  }
  await page.goto("/");
  await page.getByRole("button", { name: "Choose folder" }).click();
  await expect(page.getByRole("tree")).toBeVisible();
}

test("creates, renames and trashes a note, recording each as a turn", async ({ page, vault }) => {
  await open(page, vault);
  await page.getByRole("button", { name: "New note" }).click();
  await expect(page.getByRole("textbox")).toBeFocused();
  await page.keyboard.type("Plans");
  await page.keyboard.press("Enter");
  await expect(row(page, "Plans")).toBeFocused();
  await expect(tab(page, "Plans")).toHaveAttribute("aria-selected", "true");
  expect(await readFile(vault.file("Plans.md"), "utf8")).toBe("");

  await page.keyboard.press("Delete");
  await expect(row(page, "Plans")).toBeHidden();
  await expect(tab(page, "Plans")).toBeHidden();
  await expect(stat(vault.file("Plans.md"))).rejects.toThrow();

  const changes = (await vault.turns()).map(({ actor, changes: [change] }) => [
    actor,
    change?.op,
    change?.path,
  ]);
  expect(changes).toEqual([
    ["human:local", "created", "Untitled.md"],
    ["human:local", "renamed", "Plans.md"],
    ["human:local", "deleted", "Plans.md"],
  ]);
});

test("the tree works from the keyboard", async ({ page, vault }) => {
  await open(page, vault, { "Folder/Inside.md": "in", "Alpha.md": "a", "Beta.md": "b" });
  await row(page, "Folder").focus();
  await page.keyboard.press("ArrowRight");
  await expect(row(page, "Folder")).toHaveAttribute("aria-expanded", "true");
  await page.keyboard.press("ArrowRight");
  await expect(row(page, "Inside")).toBeFocused();
  await page.keyboard.press("ArrowLeft");
  await expect(row(page, "Folder")).toBeFocused();
  await page.keyboard.press("ArrowLeft");
  await expect(row(page, "Inside")).toBeHidden();
  await page.keyboard.press("b");
  await expect(row(page, "Beta")).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("tabpanel")).toHaveText("b");
  await page.keyboard.press("End");
  await page.keyboard.press("Home");
  await expect(row(page, "Folder")).toBeFocused();
});

test("moves with the keyboard, the menu and by dragging", async ({ page, vault }) => {
  await open(page, vault, { "Folder/x.md": "", "a.md": "a", "b.md": "b", "c.md": "c" });
  await row(page, "a").click();
  await page.keyboard.press("ControlOrMeta+x");
  await row(page, "Folder").focus();
  await page.keyboard.press("ControlOrMeta+v");
  await expect(row(page, "a")).toHaveAttribute("aria-level", "2");
  // The open tab follows the note.
  await expect(page.getByTitle("Folder/a.md")).toBeVisible();

  await row(page, "b").click({ button: "right" });
  await page.getByRole("menuitem", { name: "Cut" }).click();
  await row(page, "Folder").click({ button: "right" });
  await page.getByRole("menuitem", { name: "Move “b” here" }).click();
  await expect(row(page, "b")).toHaveAttribute("aria-level", "2");

  await row(page, "c").dragTo(row(page, "Folder"));
  await expect(row(page, "c")).toHaveAttribute("aria-level", "2");
  for (const name of ["a", "b", "c"]) {
    expect(await readFile(vault.file(`Folder/${name}.md`), "utf8")).toBe(name);
  }
});

test("a name that is taken is refused and the file is left alone", async ({ page, vault }) => {
  await open(page, vault, { "a.md": "a", "b.md": "b" });
  await row(page, "a").focus();
  await page.keyboard.press("F2");
  await expect(page.getByRole("textbox")).toBeFocused();
  await page.keyboard.type("b");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("alert")).toContainText("b.md already exists");
  expect(await readFile(vault.file("a.md"), "utf8")).toBe("a");
  expect(await readFile(vault.file("b.md"), "utf8")).toBe("b");

  await page.getByRole("button", { name: "Dismiss" }).click();
  await page.keyboard.press("Escape");
  await row(page, "a").focus();
  await page.keyboard.press("F2");
  await expect(page.getByRole("textbox")).toBeFocused();
  await page.keyboard.type("gone");
  await page.keyboard.press("Escape");
  await expect(row(page, "a")).toBeFocused();
});

test("tabs open, cycle and close", async ({ page, vault }) => {
  await open(page, vault, { "a.md": "a", "b.md": "b", "c.md": "c" });
  for (const name of ["a", "b", "c", "b"]) await row(page, name).click();
  await expect(page.getByRole("tab")).toHaveCount(3);
  await expect(tab(page, "b")).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("Control+Tab");
  await expect(page.getByRole("tabpanel")).toHaveText("c");
  await page.keyboard.press("Control+Tab");
  await expect(page.getByRole("tabpanel")).toHaveText("a");
  await page.keyboard.press("ControlOrMeta+w");
  await expect(page.getByRole("tabpanel")).toHaveText("b");
  await tab(page, "b").focus();
  await page.keyboard.press("Delete");
  await expect(page.getByRole("tabpanel")).toHaveText("c");
  await page.getByRole("button", { name: "Close c" }).click();
  await expect(page.getByText("Open a note from the list")).toBeVisible();
});

test("changes made by other programs show up", async ({ page, vault }) => {
  await open(page, vault, { "a.md": "one", "b.md": "b" });
  await row(page, "b").click();
  await row(page, "a").click();
  await expect(page.getByRole("tabpanel")).toHaveText("one");
  await writeFile(vault.file("a.md"), "two");
  await writeFile(vault.file("new.md"), "");
  await rm(vault.file("b.md"));
  await expect(page.getByRole("tabpanel")).toHaveText("two");
  await expect(row(page, "new")).toBeVisible();
  await expect(tab(page, "b")).toBeHidden();
});

test("a file that is not text says so", async ({ page, vault }) => {
  await open(page, vault, { "a.md": "" });
  await writeFile(vault.file("pic.png"), Buffer.from([0xff, 0xd8, 0x00]));
  await row(page, "pic.png").click();
  await expect(page.getByRole("alert")).toContainText("pic.png is not a text file");
});
