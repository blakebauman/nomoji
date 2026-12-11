import { readFile, rm, stat, writeFile } from "node:fs/promises";
import { closer, expect, open, openEach, panel, row, tab, tabs, test } from "./app";

test("creates, renames and trashes a note, recording each as a turn", async ({ page, vault }) => {
  await open(page, vault);
  await page.getByRole("button", { name: "New note" }).click();
  await expect(page.getByRole("textbox", { name: /New name/ })).toBeFocused();
  await page.keyboard.type("Plans");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("textbox", { name: "Note" })).toBeFocused();
  await expect(tab(page, "Plans")).toHaveAttribute("aria-selected", "true");
  expect(await readFile(vault.file("Plans.md"), "utf8")).toBe("");

  await row(page, "Plans").focus();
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
  await expect(panel(page)).toHaveText("b");
  await expect(page.getByRole("textbox", { name: "Note" })).toBeFocused();
  await row(page, "Beta").focus();
  await page.keyboard.press("End");
  await page.keyboard.press("Home");
  await expect(row(page, "Folder")).toBeFocused();
});

test("moves with the keyboard, the menu and by dragging", async ({ page, vault }) => {
  await open(page, vault, { "Folder/x.md": "", "a.md": "a", "b.md": "b", "c.md": "c" });
  await openEach(page, ["a"]);
  // This moves the files down.
  await expect(page.getByText("Open notes", { exact: true })).toBeVisible();
  await row(page, "a").focus();
  await page.keyboard.press("ControlOrMeta+x");
  await row(page, "Folder").focus();
  await page.keyboard.press("ControlOrMeta+v");
  await expect(row(page, "a")).toHaveAttribute("aria-level", "2");
  // The open tab follows the note.
  await expect(tab(page, "a")).toHaveAttribute("title", "Folder/a.md");

  const cut = page.getByRole("menuitem", { name: "Cut" });
  await row(page, "b").click({ button: "right" });
  await expect(cut).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(cut).toBeHidden();
  await expect(row(page, "b")).toBeFocused();
  await row(page, "b").click({ button: "right" });
  await expect(cut).toBeVisible();
  await page.getByRole("main").click();
  await expect(cut).toBeHidden();
  await row(page, "b").click({ button: "right" });
  await cut.click();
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
  await expect(page.getByRole("textbox", { name: /New name/ })).toBeFocused();
  await page.keyboard.type("b");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("alert")).toContainText("b.md already exists");
  expect(await readFile(vault.file("a.md"), "utf8")).toBe("a");
  expect(await readFile(vault.file("b.md"), "utf8")).toBe("b");

  await page.getByRole("button", { name: "Dismiss" }).click();
  await page.keyboard.press("Escape");
  await row(page, "a").focus();
  await page.keyboard.press("F2");
  await expect(page.getByRole("textbox", { name: /New name/ })).toBeFocused();
  await page.keyboard.type("gone");
  await page.keyboard.press("Escape");
  await expect(row(page, "a")).toBeFocused();
});

test("tabs open, cycle and close", async ({ page, vault }) => {
  await open(page, vault, { "a.md": "a", "b.md": "b", "c.md": "c" });
  await openEach(page, ["a", "b", "c", "b"]);
  await expect(tabs(page)).toHaveCount(3);
  await expect(tab(page, "b")).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("Control+Tab");
  await expect(panel(page)).toHaveText("c");
  await page.keyboard.press("Control+Tab");
  await expect(panel(page)).toHaveText("a");
  await page.keyboard.press("ControlOrMeta+w");
  await expect(panel(page)).toHaveText("b");
  await tab(page, "b").focus();
  await page.keyboard.press("Delete");
  await expect(panel(page)).toHaveText("c");
  await closer(page, "c").click();
  await expect(page.getByText("Open a note from the list")).toBeVisible();
});

test("changes made by other programs show up", async ({ page, vault }) => {
  await open(page, vault, { "a.md": "one", "b.md": "b" });
  await row(page, "b").click();
  await row(page, "a").click();
  await expect(panel(page)).toHaveText("one");
  await writeFile(vault.file("a.md"), "two");
  await writeFile(vault.file("new.md"), "");
  await rm(vault.file("b.md"));
  await expect(panel(page)).toHaveText("two");
  await expect(row(page, "new")).toBeVisible();
  await expect(tab(page, "b")).toBeHidden();
});

test("a file that is not text says so", async ({ page, vault }) => {
  await open(page, vault, { "a.md": "" });
  await writeFile(vault.file("pic.png"), Buffer.from([0xff, 0xd8, 0x00]));
  await row(page, "pic.png").click();
  await expect(page.getByRole("alert")).toContainText("pic.png is not a text file");
});

test("the tab in use stays in sight, however many there are", async ({ page, vault }) => {
  const names = Array.from({ length: 12 }, (_, at) => `Note number ${at + 1}`);
  await open(page, vault, Object.fromEntries(names.map((name) => [`${name}.md`, name])));
  await openEach(page, names);
  await expect(tabs(page)).toHaveCount(12);
  await expect(tab(page, "Note number 12")).toBeInViewport({ ratio: 1 });
  await expect(tab(page, "Note number 1")).not.toBeInViewport();
  await tab(page, "Note number 12").press("Home");
  await expect(tab(page, "Note number 1")).toBeFocused();
  await expect(tab(page, "Note number 1")).toBeInViewport({ ratio: 1 });
  await page.keyboard.press("End");
  await expect(tab(page, "Note number 12")).toBeInViewport({ ratio: 1 });
  await tabs(page).last().hover();
  await page.mouse.wheel(0, -5000);
  await expect(tab(page, "Note number 1")).toBeInViewport({ ratio: 1 });
});

test("tabs of notes with the same name say which folder each is in", async ({ page, vault }) => {
  await open(page, vault, { "Home/Plan.md": "one", "Work/Plan.md": "two" });
  for (const folder of ["Home", "Work"]) {
    await row(page, folder).click();
    await row(page, "Plan").last().dblclick();
  }
  await expect(tab(page, "Plan, Home")).toBeVisible();
  await expect(tab(page, "Plan, Work")).toHaveAttribute("aria-selected", "true");
});
