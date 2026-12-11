import { mkdir, readFile, writeFile } from "node:fs/promises";
import type { Page } from "@playwright/test";
import { editor, expect, open, row, tab, tabs, test } from "./app";

/** Nothing, if there is no such file. */
const read = (path: string) => readFile(path, "utf8").catch(() => "");

/** Runs a command from the palette. */
async function command(page: Page, name: string) {
  await page.keyboard.press("ControlOrMeta+Shift+P");
  await page.getByRole("combobox", { name: "Find a command" }).fill(name);
  await page.getByRole("option", { name }).first().click();
}

/** A pane, counting from 0. */
const pane = (page: Page, index: number) => page.locator("main .pane").nth(index);

test("panes split, share a note, and close", async ({ page, vault }) => {
  await open(page, vault, { "A.md": "one\n", "B.md": "two\n" });
  await row(page, "A").click();
  await editor(page).click();
  await page.keyboard.press("ControlOrMeta+\\");
  await expect(page.locator("main .pane")).toHaveCount(2);

  // Each edit reaches the other pane, and is saved once.
  await editor(page).nth(1).click();
  await page.keyboard.press("ControlOrMeta+Home");
  await page.keyboard.type("both ");
  await expect(editor(page).nth(0)).toContainText("both one");
  await editor(page).nth(0).click();
  await page.keyboard.press("ControlOrMeta+Home");
  await page.keyboard.type("from ");
  await expect(editor(page).nth(1)).toContainText("from both one");
  await expect.poll(() => read(vault.file("A.md"))).toBe("from both one\n");

  // A note opens in the pane in use.
  await editor(page).nth(1).click();
  await row(page, "B").click();
  await expect(pane(page, 1).getByRole("tab")).toHaveText(["A", "B"]);
  await expect(pane(page, 0).getByRole("tab")).toHaveText(["A"]);

  // Closing one of two leaves the note open.
  await pane(page, 1).getByRole("tab", { name: "A" }).click();
  await page.keyboard.press("ControlOrMeta+w");
  await expect(editor(page).nth(0)).toContainText("from both one");
  await page.keyboard.press("ControlOrMeta+w");
  await expect(page.locator("main .pane")).toHaveCount(1);
  await expect(tabs(page)).toHaveText(["A"]);
});

test("undo survives splitting", async ({ page, vault }) => {
  await open(page, vault, { "A.md": "" });
  await row(page, "A").click();
  await editor(page).click();
  await page.keyboard.type("typed");
  await page.keyboard.press("ControlOrMeta+\\");
  await page.keyboard.press("ControlOrMeta+Alt+ArrowLeft");
  await expect(editor(page).nth(0)).toBeFocused();
  await page.keyboard.press("ControlOrMeta+z");
  await expect(editor(page).nth(1)).toHaveText("");
});

test("the layout comes back, without what has gone", async ({ page, vault }) => {
  await open(page, vault, { "A.md": "one", "B.md": "two", "C.md": "three" });
  await row(page, "A").click();
  await expect(tab(page, "A")).toBeVisible();
  await command(page, "Split down");
  await expect(page.locator("main .pane")).toHaveCount(2);
  await row(page, "B").click();
  await expect(tab(page, "B")).toBeVisible();
  const divider = page.getByRole("separator", { name: "Resize panes" });
  await divider.focus();
  await page.keyboard.press("ArrowDown");
  await expect(divider).toHaveAttribute("aria-valuenow", "52");
  await command(page, "Split right");
  await row(page, "C").click();
  await expect(tab(page, "C")).toBeVisible();
  await page.keyboard.press("ControlOrMeta+Shift+L");
  await expect(page.getByRole("tree")).toBeHidden();
  const saved = () => read(vault.file(".nomoji/workspace.json"));
  await expect.poll(saved).toContain('"sidebar": false');
  await page.evaluate(() => window.dispatchEvent(new Event("blur")));
  await expect.poll(saved).toContain("C.md");

  await page.reload();
  await expect(page.locator("main .pane")).toHaveCount(3);
  await expect(divider.first()).toHaveAttribute("aria-valuenow", "52");
  await expect(page.getByRole("tree")).toBeHidden();
  await expect(pane(page, 2).getByRole("tab", { selected: true })).toHaveText("C");

  // Whatever is in the file, the vault opens.
  await writeFile(vault.file(".nomoji/workspace.json"), '{"root": 3}');
  await page.reload();
  await expect(page.locator("main .pane")).toHaveCount(1);
});

test("a tab can be dragged to another pane", async ({ page, vault }) => {
  await open(page, vault, { "A.md": "one", "B.md": "two" });
  await row(page, "A").click();
  await row(page, "B").click();
  await expect(tab(page, "B")).toBeVisible();
  await page.getByRole("button", { name: "Split right" }).click();
  await pane(page, 0).getByRole("tab", { name: "A" }).dragTo(pane(page, 1).getByRole("tablist"));
  await expect(pane(page, 1).getByRole("tab")).toHaveText(["B", "A"]);
  await expect(pane(page, 0).getByRole("tab")).toHaveText(["B"]);
});

test("the palette finds and runs commands", async ({ page, vault }) => {
  await open(page, vault, { "A.md": "one", "Folder/B.md": "two" });
  await page.keyboard.press("ControlOrMeta+Shift+P");
  // Only what applies is offered: no note is open.
  await expect(page.getByRole("option", { name: "Settings" })).toBeVisible();
  await expect(page.getByRole("option", { name: "Rename note" })).toBeHidden();
  await page.keyboard.press("Escape");

  await row(page, "A").click();
  await command(page, "Move note to a folder");
  await page.getByRole("option", { name: "Folder" }).click();
  await expect.poll(() => read(vault.file("Folder/A.md"))).toBe("one");
  await expect(row(page, "A")).toHaveAttribute("aria-level", "2");
  await command(page, "Rename note");
  await expect(page.getByRole("textbox", { name: "New name for A" })).toBeFocused();
  await page.keyboard.type("Z");
  await page.keyboard.press("Enter");
  await expect(tab(page, "Z")).toBeVisible();
  await command(page, "Move note to the trash");
  await expect(tabs(page)).toHaveCount(0);

  // What was last chosen comes first.
  await page.keyboard.press("ControlOrMeta+Shift+P");
  await page.keyboard.press("ArrowUp");
  await page.keyboard.press("Escape");
  await command(page, "Show tags");
  await expect(page.getByRole("tab", { name: "Tags" })).toBeFocused();
  await page.keyboard.press("ControlOrMeta+Shift+P");
  await expect(page.getByRole("option").first()).toHaveText(/^Show tags/);
});

test("settings are kept in the vault", async ({ page, vault }) => {
  await open(page, vault, { "A.md": "one" });
  await row(page, "A").click();
  await page.keyboard.press("ControlOrMeta+,");
  await page.getByRole("radio", { name: "Graphite" }).check();
  await expect(page.locator("html")).toHaveCSS("background-color", "rgb(247, 247, 247)");
  await page.getByRole("radio", { name: "One Dark" }).check();
  await page.getByRole("spinbutton", { name: "Text size" }).fill("20");
  await page.getByRole("tab", { name: "Appearance" }).press("ArrowDown");
  await page.getByRole("checkbox", { name: "Check spelling" }).uncheck();
  const saved = async () => JSON.parse((await read(vault.file(".nomoji/settings.json"))) || "{}");
  await expect.poll(saved).toMatchObject({ theme: "oneDark", textSize: 20, spellCheck: false });
  await page.keyboard.press("Escape");
  await expect.poll(() => read(vault.file(".nomoji/workspace.json"))).toContain("A.md");
  await page.reload();
  await expect(editor(page)).toHaveCSS("font-size", "20px");
  await expect(editor(page)).toHaveCSS("color-scheme", "dark");
  await expect(page.locator("html")).toHaveCSS("background-color", "rgb(40, 44, 52)");
  await expect(editor(page)).toHaveAttribute("spellcheck", "false");
});

test("a snippet stays off until it is switched on", async ({ page, vault }) => {
  await open(page, vault, { "A.md": "one" });
  await mkdir(vault.file(".nomoji/snippets"), { recursive: true });
  await writeFile(vault.file(".nomoji/snippets/red.css"), ":root { --ink: rgb(255, 0, 0); }");
  await row(page, "A").click();
  await page.keyboard.press("ControlOrMeta+,");
  await page.getByRole("tab", { name: "CSS snippets" }).click();
  const snippet = page.getByRole("checkbox", { name: "red" });
  await expect(snippet).not.toBeChecked();
  await expect(page.locator("html")).not.toHaveCSS("color", "rgb(255, 0, 0)");
  await snippet.check();
  await expect(page.locator("html")).toHaveCSS("color", "rgb(255, 0, 0)");
  await page.reload();
  await expect(page.locator("html")).toHaveCSS("color", "rgb(255, 0, 0)");
});

/** Makes a note wait to open until the returned function is called. */
async function holdOpening(page: Page, path: string) {
  await page.evaluate((path) => {
    const internals = Reflect.get(window, "__TAURI_INTERNALS__");
    const { invoke } = internals;
    const released = new Promise((resolve) => Object.assign(window, { __release: resolve }));
    internals.invoke = async (cmd: string, args: { path?: string }) => {
      if (cmd === "open_note" && args.path === path) await released;
      return invoke(cmd, args);
    };
  }, path);
  return () => page.evaluate(() => Reflect.get(window, "__release")());
}

test("a note that is slow to open doesn't replace what was asked for later", async ({
  page,
  vault,
}) => {
  await open(page, vault, { "A.md": "one", "B.md": "two" });
  const release = await holdOpening(page, "A.md");
  await row(page, "A").click();
  await row(page, "B").click();
  await expect(editor(page)).toHaveText("two");
  await page.keyboard.press("ControlOrMeta+,");
  const settings = page.getByRole("heading", { name: /^Settings for/ });
  await expect(settings).toBeVisible();
  await release();
  await expect(tab(page, "A")).toBeVisible();
  await expect(settings).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(editor(page)).toHaveText("two");
});

test("a note that is slow to open doesn't interrupt renaming", async ({ page, vault }) => {
  await open(page, vault, { "A.md": "one" });
  const release = await holdOpening(page, "A.md");
  await row(page, "A").click();
  await row(page, "A").press("F2");
  const name = page.getByRole("textbox", { name: "New name for A" });
  await expect(name).toBeFocused();
  await release();
  await expect(editor(page)).toHaveText("one");
  await name.fill("B");
  await page.keyboard.press("Enter");
  await expect(tab(page, "B")).toBeVisible();
});
