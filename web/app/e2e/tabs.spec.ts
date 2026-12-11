import { readFile, rename, rm, writeFile } from "node:fs/promises";
import type { Page } from "@playwright/test";
import { closer, editor, expect, open, openEach, panel, row, tab, tabs, test } from "./app";

const pane = (page: Page, index: number) => page.locator("main .pane").nth(index);
const notes = { "a.md": "one", "b.md": "two", "c.md": "three" };
const item = (page: Page, name: string) => page.getByRole("menuitem", { name, exact: true });

/** Long enough for an edit to have been saved. */
const saved = (page: Page) => page.waitForTimeout(800);

test("a tab or a file dropped on a note leaves what it says alone", async ({ page, vault }) => {
  await open(page, vault, notes);
  await openEach(page, ["a", "b"]);
  await tab(page, "a").dragTo(editor(page));
  await row(page, "c").dragTo(editor(page));
  await expect(tabs(page)).toHaveText(["a", "b"]);
  await page.keyboard.press("ControlOrMeta+\\");
  await expect(page.locator("main .pane")).toHaveCount(2);
  // On another pane's note, it goes to that pane.
  await pane(page, 0).getByRole("tab", { name: "a" }).dragTo(pane(page, 1).locator(".cm-content"));
  await expect(pane(page, 1).getByRole("tab")).toHaveText(["b", "a"]);
  await saved(page);
  for (const [name, text] of Object.entries(notes)) {
    expect(await readFile(vault.file(name), "utf8")).toBe(text);
  }
});

test("tabs move by dragging and by command", async ({ page, vault }) => {
  await open(page, vault, notes);
  await openEach(page, ["a", "b", "c"]);
  await tab(page, "c").dragTo(tab(page, "a"), { targetPosition: { x: 5, y: 10 } });
  await expect(tabs(page)).toHaveText(["c", "a", "b"]);
  const { width = 0 } = (await tab(page, "b").boundingBox()) ?? {};
  await tab(page, "c").dragTo(tab(page, "b"), { targetPosition: { x: width / 2 + 3, y: 10 } });
  await expect(tabs(page)).toHaveText(["a", "b", "c"]);
  await page.keyboard.press("ControlOrMeta+Shift+P");
  await page.getByRole("combobox", { name: "Find a command" }).fill("Move tab left");
  await page.keyboard.press("Enter");
  await expect(tabs(page)).toHaveText(["a", "c", "b"]);
});

test("closing with settings over a note closes settings", async ({ page, vault }) => {
  await open(page, vault, notes);
  await openEach(page, ["a", "b"]);
  for (const key of ["ControlOrMeta+w", "Control+Tab"]) {
    await page.keyboard.press("ControlOrMeta+,");
    await expect(page.getByRole("region", { name: "Settings" })).toBeVisible();
    await page.keyboard.press(key);
    await expect(page.getByRole("region", { name: "Settings" })).toBeHidden();
    await expect(tab(page, "b")).toHaveAttribute("aria-selected", "true");
    await expect(tabs(page)).toHaveCount(2);
  }
});

test("a closed tab opens again, where it was", async ({ page, vault }) => {
  const long = Array.from({ length: 300 }, (_, at) => `Line ${at}`).join("\n\n");
  await open(page, vault, { ...notes, "b.md": long });
  await openEach(page, ["a", "b", "c"]);
  await tab(page, "b").click();
  const scroller = panel(page).locator(".cm-scroller");
  await scroller.evaluate((element) => element.scrollTo(0, 3000));
  await expect.poll(() => scroller.evaluate((element) => element.scrollTop)).toBeGreaterThan(2500);
  await page.waitForTimeout(200);
  await page.keyboard.press("ControlOrMeta+w");
  await page.keyboard.press("ControlOrMeta+w");
  await expect(tabs(page)).toHaveText(["a"]);
  await page.keyboard.press("ControlOrMeta+w");
  await expect(page.getByText("opens the last one again")).toBeFocused();
  for (const now of [["a"], ["a", "c"], ["a", "b", "c"]]) {
    await page.keyboard.press("ControlOrMeta+Shift+t");
    await expect(tabs(page)).toHaveText(now);
  }
  await expect(tab(page, "b")).toHaveAttribute("aria-selected", "true");
  await expect(editor(page)).toBeFocused();
  await expect.poll(() => scroller.evaluate((element) => element.scrollTop)).toBeGreaterThan(2500);
});

test("a tab follows a note that another program moves", async ({ page, vault }) => {
  await open(page, vault, notes);
  await openEach(page, ["a", "b"]);
  await rename(vault.file("b.md"), vault.file("moved.md"));
  await expect(tabs(page)).toHaveText(["a", "moved"]);
  await editor(page).click();
  await page.keyboard.press("ControlOrMeta+End");
  await page.keyboard.type(" more");
  await expect.poll(() => readFile(vault.file("moved.md"), "utf8")).toBe("two more");
});

test("a tab says why it closes by itself", async ({ page, vault }) => {
  await open(page, vault, notes);
  await openEach(page, ["a", "b"]);
  await rm(vault.file("b.md"));
  const notice = page.getByText("“b” is no longer there");
  await expect(notice).toBeVisible();
  await expect(tabs(page)).toHaveText(["a"]);
  await page.getByRole("button", { name: "Show history" }).click();
  await expect(notice).toBeHidden();
  await expect(page.getByRole("tab", { name: "History" })).toBeFocused();
});

test("closing a pane keeps its notes", async ({ page, vault }) => {
  await open(page, vault, notes);
  await openEach(page, ["a"]);
  await page.keyboard.press("ControlOrMeta+\\");
  await openEach2(page, ["b", "c"]);
  await pane(page, 1).getByRole("button", { name: "Close pane" }).click();
  await expect(page.locator("main .pane")).toHaveCount(1);
  await expect(tabs(page)).toHaveText(["a", "b", "c"]);
});

/** As `openEach`, where a note may be in two panes. */
async function openEach2(page: Page, names: string[]) {
  for (const name of names) {
    await row(page, name).dblclick();
    await expect(pane(page, 1).getByRole("tab", { name, exact: true })).toBeVisible();
  }
}

test("a note clicked in the list is kept once there is more to do with it", async ({
  page,
  vault,
}) => {
  await open(page, vault, notes);
  await row(page, "a").click();
  await expect(tabs(page)).toHaveText(["a"]);
  await row(page, "b").click();
  await expect(tabs(page)).toHaveText(["b"]);
  await editor(page).click();
  await page.keyboard.type("!");
  await row(page, "c").click();
  await expect(tabs(page)).toHaveText(["b", "c"]);
  await tab(page, "c").dblclick();
  await row(page, "a").click();
  await expect(tabs(page)).toHaveText(["b", "c", "a"]);
  // Clicking one that has a tab goes to it.
  await row(page, "b").click();
  await expect(tab(page, "b")).toHaveAttribute("aria-selected", "true");
  await expect(tabs(page)).toHaveCount(3);
});

test("a tab has a menu", async ({ page, vault }) => {
  await open(page, vault, notes);
  await openEach(page, ["a", "b", "c"]);
  await tab(page, "a").click({ button: "right" });
  await item(page, "Close to the right").click();
  await expect(tabs(page)).toHaveText(["a"]);
  await page.keyboard.press("ControlOrMeta+Shift+t");
  await page.keyboard.press("ControlOrMeta+Shift+t");
  await expect(tabs(page)).toHaveCount(3);
  await tab(page, "b").focus();
  await page.keyboard.press("Shift+F10");
  await expect(item(page, "Close")).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("menu")).toBeHidden();
  await tab(page, "b").click({ button: "right" });
  await item(page, "Close others").click();
  await expect(tabs(page)).toHaveText(["b"]);
  await tab(page, "b").click({ button: "right" });
  await item(page, "Show in files").click();
  await expect(row(page, "b")).toBeFocused();
});

test("tabs have the usual keys", async ({ page, vault }) => {
  await open(page, vault, notes);
  await openEach(page, ["a", "b", "c"]);
  const selected = (name: string) =>
    expect(tab(page, name)).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("ControlOrMeta+1");
  await selected("a");
  await page.keyboard.press("ControlOrMeta+9");
  await selected("c");
  await page.keyboard.press("ControlOrMeta+Shift+BracketLeft");
  await selected("b");
  await page.keyboard.press("ControlOrMeta+Shift+BracketRight");
  await selected("c");
  await tab(page, "c").focus();
  // Not for the tabs, with another key held.
  await page.keyboard.press("Alt+ArrowLeft");
  await selected("c");
  await page.keyboard.press("Backspace");
  await expect(tabs(page)).toHaveText(["a", "b"]);
  await expect(tab(page, "b")).toBeFocused();
});

test("closing with the mouse goes back to writing", async ({ page, vault }) => {
  await open(page, vault, notes);
  await openEach(page, ["a", "b", "c"]);
  await closer(page, "c").click();
  await expect(tabs(page)).toHaveText(["a", "b"]);
  await expect(editor(page)).toBeFocused();
  // Anywhere on the tab.
  await tab(page, "a").hover();
  await closer(page, "a").click({ button: "middle" });
  await expect(tabs(page)).toHaveText(["b"]);
  await expect(editor(page)).toBeFocused();
});

test("tabs that do not fit are in a menu", async ({ page, vault }) => {
  const names = Array.from({ length: 12 }, (_, at) => `Note ${at + 1}`);
  await open(page, vault, Object.fromEntries(names.map((name) => [`${name}.md`, name])));
  await openEach(page, names);
  const more = page.getByRole("button", { name: /more open notes/ });
  await more.click();
  await expect(more).toHaveAttribute("aria-expanded", "true");
  await more.click();
  await expect(page.getByRole("menu")).toBeHidden();
  await more.click();
  await item(page, "Note 1").click();
  await expect(tab(page, "Note 1")).toHaveAttribute("aria-selected", "true");
  await expect(tab(page, "Note 1")).toBeInViewport({ ratio: 1 });
  // Each says enough of its name.
  const cut = await tabs(page).evaluateAll((all) =>
    all.filter((tab) => {
      const name = tab.querySelector(".title > span");
      return name && name.scrollWidth > name.clientWidth;
    }),
  );
  expect(cut).toEqual([]);
});

test("tabs of the same name in different panes say their folders", async ({ page, vault }) => {
  await open(page, vault, { "Home/Plan.md": "one", "Plan.md": "two" });
  await row(page, "Home").click();
  await row(page, "Plan").first().dblclick();
  await page.keyboard.press("ControlOrMeta+\\");
  await row(page, "Plan").last().dblclick();
  await expect(tab(page, "Plan, Home").first()).toBeVisible();
  await expect(tab(page, `Plan, ${vault.path.split("/").at(-1)}`)).toBeVisible();
});

test("a tab says that an agent changed its note, until that is reviewed", async ({
  page,
  vault,
}) => {
  await writeFile(vault.file("Plan.md"), "First\n");
  await vault.agentTurn({
    intent: "Expand the plan",
    memo: "Done.",
    writes: [{ edit: "Plan.md", content: "First\nSecond\n" }],
  });
  await open(page, vault);
  await row(page, "Plan").dblclick();
  await expect(tab(page, "Plan, changed by researcher, not reviewed yet")).toBeVisible();
  await rename(vault.file("Plan.md"), vault.file("Plan 2.md"));
  await expect(tab(page, "Plan 2, changed by researcher, not reviewed yet")).toBeVisible();
  await page.keyboard.press("ControlOrMeta+Shift+e");
  await page.getByRole("button", { name: /Expand the plan/ }).click();
  await page.getByRole("button", { name: "Accept" }).click();
  await expect(tab(page, "Plan 2")).toBeVisible();
});

test("a pane too small to split stays whole", async ({ page, vault }) => {
  await page.setViewportSize({ width: 560, height: 500 });
  await open(page, vault, notes);
  await openEach(page, ["a"]);
  await page.keyboard.press("ControlOrMeta+\\");
  const notice = page.getByText("no room");
  await expect(notice).toBeVisible();
  await expect(page.locator("main .pane")).toHaveCount(1);
});

test("when only the note shows, switching shows the tabs for a moment", async ({ page, vault }) => {
  await open(page, vault, notes);
  await openEach(page, ["a", "b"]);
  await page.keyboard.press("ControlOrMeta+.");
  await expect(tabs(page).first()).toBeHidden();
  await page.keyboard.press("Control+Tab");
  await expect(tab(page, "a")).toBeVisible();
  await expect(tabs(page).first()).toBeHidden();
});

test("looking at notes from the keyboard leaves it in the list", async ({ page, vault }) => {
  await open(page, vault, notes);
  await row(page, "a").focus();
  for (const name of ["a", "b"]) {
    await page.keyboard.press("Space");
    await expect(page.getByRole("tab", { name: `${name}, preview`, exact: true })).toBeVisible();
    await page.keyboard.press("Space");
    await expect(row(page, name)).toBeFocused();
    await page.keyboard.press("ArrowDown");
  }
  await expect(row(page, "c")).toBeFocused();
  await page.waitForTimeout(700);
  expect(await readFile(vault.file("a.md"), "utf8")).toBe("one");
});

test("a note that moves to another pane keeps its place and can be undone", async ({
  page,
  vault,
}) => {
  await open(page, vault, { "a.md": "one", "b.md": "line\n\n".repeat(400) });
  await openEach(page, ["a", "b"]);
  await editor(page).click();
  await page.keyboard.press("ControlOrMeta+End");
  await page.keyboard.type("new");
  await page.keyboard.press("ControlOrMeta+\\");
  const scroller = pane(page, 1).locator(".panel:not([hidden]) .cm-scroller");
  await expect.poll(() => scroller.evaluate((element) => element.scrollTop)).toBeGreaterThan(2000);
  await expect(editor(page).last()).toContainText("new");
  await page.keyboard.press("ControlOrMeta+z");
  await expect(editor(page).last()).not.toContainText("new");
  await page.keyboard.press("ControlOrMeta+Shift+Z");
  await expect(editor(page).last()).toContainText("new");
});

test("closing the pane in use keeps what it shows", async ({ page, vault }) => {
  await open(page, vault, notes);
  await openEach(page, ["a"]);
  await page.keyboard.press("ControlOrMeta+\\");
  await openEach2(page, ["b"]);
  await pane(page, 1).getByRole("button", { name: "Close pane" }).click();
  await expect(tab(page, "b")).toHaveAttribute("aria-selected", "true");
});

test("a menu opened with the mouse gives back the keyboard", async ({ page, vault }) => {
  await open(page, vault, notes);
  await openEach(page, ["a", "b"]);
  await editor(page).click();
  await tab(page, "b").click({ button: "right" });
  await expect(item(page, "Close")).toBeFocused();
  expect(await page.evaluate(() => getSelection()?.toString())).toBe("");
  await page.keyboard.press("Escape");
  await expect(editor(page)).toBeFocused();
});

test("two quick presses close two tabs, though one is not saved yet", async ({ page, vault }) => {
  await open(page, vault, notes);
  await openEach(page, ["a", "b", "c"]);
  await editor(page).click();
  await page.keyboard.type("!");
  await page.keyboard.press("ControlOrMeta+w");
  await page.keyboard.press("ControlOrMeta+w");
  await expect(tabs(page)).toHaveText(["a"]);
  await page.keyboard.press("ControlOrMeta+Shift+t");
  await page.keyboard.press("ControlOrMeta+Shift+t");
  await expect(tabs(page)).toHaveText(["a", "b", "c"]);
});

test("the tabs stay where the user scrolls them", async ({ page, vault }) => {
  const names = Array.from({ length: 16 }, (_, at) => `Note ${at + 10}`);
  await open(page, vault, Object.fromEntries(names.map((name) => [`${name}.md`, name])));
  await openEach(page, names);
  const list = page.getByRole("tablist", { name: "Open notes" });
  await list.evaluate((element) => element.scrollTo(0, 0));
  await writeFile(vault.file("New.md"), "new");
  await expect(row(page, "New")).toBeVisible();
  expect(await list.evaluate((element) => element.scrollLeft)).toBe(0);
});

test("a tab shows its note in the file list", async ({ page, vault }) => {
  await open(page, vault, { "Home/Plan.md": "one", "a.md": "two" });
  await row(page, "Home").click();
  await openEach(page, ["Plan"]);
  await row(page, "Home").click();
  await expect(row(page, "Plan")).toBeHidden();
  await tab(page, "Plan").click({ button: "right" });
  await item(page, "Show in files").click();
  await expect(row(page, "Plan")).toBeFocused();
});

test("a note that comes back at once keeps its tab", async ({ page, vault }) => {
  await open(page, vault, notes);
  await openEach(page, ["a", "b"]);
  await rm(vault.file("b.md"));
  await expect(row(page, "b")).toBeHidden();
  await writeFile(vault.file("b.md"), "back");
  await expect(editor(page)).toHaveText("back");
  await page.waitForTimeout(2000);
  await expect(tabs(page)).toHaveText(["a", "b"]);
  await rm(vault.file("b.md"));
  await expect(tabs(page)).toHaveText(["a"]);
  await writeFile(vault.file("b.md"), "again");
  await expect(row(page, "b")).toBeVisible();
  await page.keyboard.press("ControlOrMeta+Shift+t");
  await expect(tabs(page)).toHaveText(["a", "b"]);
});

test("closing others leaves only those that can't close", async ({ page, vault }) => {
  await open(page, vault, notes);
  await openEach(page, ["a", "b", "c"]);
  await tab(page, "b").click();
  await page.keyboard.type("mine");
  await writeFile(vault.file("b.md"), "theirs");
  await expect(page.getByRole("alert")).toBeVisible();
  await tab(page, "a").click({ button: "right" });
  await item(page, "Close others").click();
  await expect(tabs(page)).toHaveText(["a", "b"]);
  await expect(page.getByRole("button", { name: "Keep my version" })).toBeFocused();
});
