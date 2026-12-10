import { readFile } from "node:fs/promises";
import type { Page } from "@playwright/test";
import { editor, expect, open, row, type TestVault, tab, test } from "./app";

async function write(page: Page, vault: TestVault, text: string) {
  await open(page, vault, { "a.md": text, "Other.md": "x" });
  await row(page, "a").click();
  await expect(tab(page, "a")).toBeVisible();
  await expect(editor(page)).toBeFocused();
}

const bar = (page: Page) => page.getByRole("toolbar", { name: "Format" });

test("a bar formats what is selected", async ({ page, vault }) => {
  await write(page, vault, "some words");
  await expect(bar(page)).toBeHidden();
  await editor(page)
    .getByText("some words")
    .dblclick({ position: { x: 5, y: 10 } });
  await bar(page).getByRole("button", { name: "Bold" }).click();
  await expect.poll(() => readFile(vault.file("a.md"), "utf8")).toBe("**some** words");
  await expect(bar(page).getByRole("button", { name: "Bold" })).toHaveAttribute(
    "aria-pressed",
    "true",
  );
  // From the keyboard
  await page.keyboard.press("Alt+F10");
  await expect(bar(page).getByRole("button", { name: "Bold" })).toBeFocused();
  await page.keyboard.press("ArrowRight");
  await page.keyboard.press("Enter");
  await expect.poll(() => readFile(vault.file("a.md"), "utf8")).toBe("***some*** words");
  await page.keyboard.press("Escape");
  await expect(editor(page)).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(bar(page)).toBeHidden();
  await page.keyboard.press("ControlOrMeta+b");
  await expect.poll(() => readFile(vault.file("a.md"), "utf8")).toBe("*some* words");
  await page.keyboard.press("ControlOrMeta+Shift+P");
  await page.getByRole("combobox").fill("clear formatting");
  await page.keyboard.press("Enter");
  await expect.poll(() => readFile(vault.file("a.md"), "utf8")).toBe("some words");
});

test("typing / or @ on an empty line inserts", async ({ page, vault }) => {
  await write(page, vault, "");
  await page.keyboard.type("/head");
  await expect(page.getByRole("option", { name: "Heading 1" })).toBeVisible();
  await page.keyboard.press("Enter");
  await page.keyboard.type("Title");
  await page.keyboard.press("Enter");
  await page.keyboard.type("@");
  await expect(page.getByRole("option").first()).toContainText("Heading 1");
  await page.keyboard.type("code");
  await expect(page.getByRole("option")).toHaveCount(1);
  await page.keyboard.press("Enter");
  await page.keyboard.type("js");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.type("/ab");
  await expect(page.getByRole("option")).toHaveCount(0);
  await expect.poll(() => readFile(vault.file("a.md"), "utf8")).toBe("# Title\n```js\n/ab\n```");
  await page.keyboard.press("ControlOrMeta+a");
  await page.keyboard.type("/link");
  await expect(page.getByRole("option", { name: "Link to a note" })).toBeVisible();
  await page.keyboard.press("Enter");
  await page.keyboard.type("Oth");
  await expect(page.getByRole("option", { name: "Other" })).toBeVisible();
  await page.keyboard.press("Enter");
  await expect.poll(() => readFile(vault.file("a.md"), "utf8")).toBe("[[Other]]");
});

test("focus, typewriter and source modes", async ({ page, vault }) => {
  await write(page, vault, `first\n\n**second**\n\n${"more\n\n".repeat(60)}last`);
  const line = (text: string) => editor(page).locator(".cm-line", { hasText: text }).first();
  await page.keyboard.press("ControlOrMeta+Shift+J");
  await expect(line("second")).toHaveCSS("opacity", "0.35");
  await expect(line("first")).toHaveCSS("opacity", "1");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("ArrowDown");
  await expect(line("second")).toHaveCSS("opacity", "1");
  await page.keyboard.press("ControlOrMeta+Shift+J");
  await expect(line("first")).toHaveCSS("opacity", "1");

  await page.keyboard.press("ArrowUp");
  await expect(line("second")).toHaveText("second");
  await page.keyboard.press("ControlOrMeta+e");
  await expect(line("second")).toHaveText("**second**");
  await page.keyboard.press("ControlOrMeta+e");
  await expect(line("second")).toHaveText("second");

  await page.keyboard.press("ControlOrMeta+,");
  await page.getByRole("tab", { name: "Editing" }).click();
  await page.getByRole("checkbox", { name: "Typewriter mode" }).check();
  await page.keyboard.press("Escape");
  await expect(editor(page)).toBeFocused();
  for (let count = 0; count < 30; count++) await page.keyboard.press("ArrowDown");
  const middle = () =>
    page.evaluate(() => {
      const caret = getSelection()?.focusNode;
      const element = caret instanceof Element ? caret : caret?.parentElement;
      const scroller = document.querySelector(".panel:not([hidden]) .cm-scroller");
      if (!element || !scroller) return 1000;
      const [line, area] = [element.getBoundingClientRect(), scroller.getBoundingClientRect()];
      return Math.abs(line.top + line.height / 2 - (area.top + area.height / 2));
    });
  await expect.poll(middle).toBeLessThan(30);
});

test("typing over several lines leaves only what was typed", async ({ page, vault }) => {
  await write(page, vault, "one\ntwo\nthree");
  await page.keyboard.press("ControlOrMeta+a");
  await page.keyboard.type("new");
  await expect.poll(() => readFile(vault.file("a.md"), "utf8")).toBe("new");
});
