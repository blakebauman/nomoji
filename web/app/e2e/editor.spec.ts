import { readFile, rm, stat, writeFile } from "node:fs/promises";
import { editor, expect, open, row, tab, test } from "./app";

test("edits are saved as one turn", async ({ page, vault }) => {
  await open(page, vault, { "a.md": "one\r\ntwo\r\n" });
  await row(page, "a").click();
  await editor(page).press("ControlOrMeta+Home");
  await page.keyboard.type("Hello ");
  await expect.poll(() => readFile(vault.file("a.md"), "utf8")).toBe("Hello one\r\ntwo\r\n");
  await page.keyboard.type("again ");
  await page.keyboard.press("ControlOrMeta+w");
  await expect(tab(page, "a")).toBeHidden();
  expect(await readFile(vault.file("a.md"), "utf8")).toBe("Hello again one\r\ntwo\r\n");
  await expect.poll(async () => (await vault.turns())[0]?.state).toBe("completed");
  const [turn, ...others] = await vault.turns();
  expect(others).toEqual([]);
  expect(turn).toMatchObject({
    actor: "human:local",
    state: "completed",
    changes: [{ op: "modified", path: "a.md" }],
  });
});

test("Markdown is previewed except on the cursor's line", async ({ page, vault }) => {
  await open(page, vault, { "a.md": "# Title\n\n- [ ] **bold** task\n" });
  await row(page, "a").click();
  await editor(page).press("ControlOrMeta+Home");
  await expect(editor(page).locator(".cm-line").nth(0)).toHaveText("# Title");
  await expect(editor(page).locator(".cm-line").nth(2)).toHaveText("bold task");
  await page.getByRole("checkbox", { name: "Task done" }).click();
  await expect(page.getByRole("checkbox")).toBeChecked();
  await expect
    .poll(() => readFile(vault.file("a.md"), "utf8"))
    .toBe("# Title\n\n- [x] **bold** task\n");
  await page.keyboard.press("ControlOrMeta+End");
  await expect(editor(page).locator(".cm-line").nth(0)).toHaveText("Title");
});

test("undo survives switching tabs and renaming", async ({ page, vault }) => {
  await open(page, vault, { "a.md": "one", "b.md": "" });
  await row(page, "a").click();
  await editor(page).press("ControlOrMeta+End");
  await page.keyboard.type(" two");
  await row(page, "b").click();
  await expect(tab(page, "b")).toHaveAttribute("aria-selected", "true");
  await row(page, "a").focus();
  await page.keyboard.press("F2");
  await expect(page.getByRole("textbox", { name: /New name/ })).toBeFocused();
  await page.keyboard.type("renamed");
  await page.keyboard.press("Enter");
  await tab(page, "renamed").click();
  await expect(editor(page)).toHaveText("one two");
  await editor(page).press("ControlOrMeta+z");
  await expect(editor(page)).toHaveText("one");
  await expect.poll(() => readFile(vault.file("renamed.md"), "utf8")).toBe("one");
});

test.describe("when another program changes a note with unsaved edits", () => {
  test.beforeEach(async ({ page, vault }) => {
    await open(page, vault, { "a.md": "base" });
    await row(page, "a").click();
    await editor(page).press("ControlOrMeta+End");
    // Land both edits inside the autosave delay.
    await page.keyboard.type(" mine");
    await writeFile(vault.file("a.md"), "theirs");
    await expect(page.getByRole("alert")).toContainText("Another program changed this note");
    await expect(editor(page)).toHaveText("base mine");
    expect(await readFile(vault.file("a.md"), "utf8")).toBe("theirs");
  });

  test("keeping mine leaves theirs in the history", async ({ page, vault }) => {
    await page.getByRole("button", { name: "Keep my version" }).click();
    await expect(page.getByRole("alert")).toBeHidden();
    await expect.poll(() => readFile(vault.file("a.md"), "utf8")).toBe("base mine");
    const diffs = (await vault.turns()).map((turn) => [turn.actor, turn.changes[0]?.diff]);
    expect(diffs).toEqual([
      ["external", expect.stringContaining("+theirs")],
      ["human:local", expect.stringContaining("+base mine")],
    ]);
  });

  test("using theirs leaves mine in the history", async ({ page, vault }) => {
    await page.getByRole("button", { name: "Use the version on disk" }).click();
    await expect(editor(page)).toHaveText("theirs");
    await expect(page.getByRole("alert")).toBeHidden();
    await expect.poll(() => readFile(vault.file("a.md"), "utf8")).toBe("theirs");
    const diffs = (await vault.turns()).map((turn) => [turn.actor, turn.changes[0]?.diff]);
    expect(diffs).toEqual([
      ["external", expect.stringContaining("+theirs")],
      ["human:local", expect.stringContaining("+base mine")],
      ["human:local", expect.stringContaining("+theirs")],
    ]);
  });

  test("the tab stays open until it is settled", async ({ page }) => {
    await page.keyboard.press("ControlOrMeta+w");
    await expect(tab(page, "a, not saved")).toBeVisible();
    await expect(page.getByRole("alert")).toContainText("Choose a version before closing it.");
    await expect(page.getByRole("button", { name: "Keep my version" })).toBeFocused();
  });

  test("closing the app keeps mine and asks again next time", async ({ page, vault }) => {
    await page.keyboard.type(", continued");
    await page.evaluate(() => Reflect.get(window, "__coreEvent")("tauri://close-requested", null));
    await expect.poll(() => page.evaluate(() => Reflect.get(window, "__closed"))).toBe(true);
    await page.reload();
    await expect(page.getByRole("alert")).toContainText("NOMOJI closed with unsaved changes");
    await expect(editor(page)).toHaveText("base mine, continued");
    expect(await readFile(vault.file("a.md"), "utf8")).toBe("theirs");
    await page.getByRole("button", { name: "Keep my version" }).click();
    await expect.poll(() => readFile(vault.file("a.md"), "utf8")).toBe("base mine, continued");
    await expect
      .poll(() => stat(vault.file(".nomoji/drafts.json")).catch(() => "gone"))
      .toBe("gone");
  });

  test("a crash keeps mine, even if the note is then deleted", async ({ page, vault }) => {
    await expect
      .poll(() => readFile(vault.file(".nomoji/drafts.json"), "utf8").catch(() => ""))
      .toContain("base mine");
    await page.goto("about:blank");
    await rm(vault.file("a.md"));
    await page.goto("/");
    await expect(page.getByRole("alert")).toContainText("no longer on disk");
    await page.getByRole("button", { name: "Keep my version" }).click();
    await expect.poll(() => readFile(vault.file("a.md"), "utf8").catch(() => "")).toBe("base mine");
  });
});

test("a note deleted elsewhere while being edited can be kept", async ({ page, vault }) => {
  await open(page, vault, { "a.md": "base" });
  await row(page, "a").click();
  await editor(page).press("ControlOrMeta+End");
  await page.keyboard.type(" mine");
  await rm(vault.file("a.md"));
  await expect(page.getByRole("alert")).toContainText("moved or deleted this note");
  await page.getByRole("button", { name: "Keep my version" }).click();
  await expect(page.getByRole("alert")).toBeHidden();
  await expect.poll(() => readFile(vault.file("a.md"), "utf8")).toBe("base mine");
});

test("closing the window saves first", async ({ page, vault }) => {
  await open(page, vault, { "a.md": "" });
  await row(page, "a").click();
  await editor(page).press("a");
  await page.evaluate(() => Reflect.get(window, "__coreEvent")("tauri://close-requested", null));
  await expect.poll(() => page.evaluate(() => Reflect.get(window, "__closed") === true)).toBe(true);
  expect(await readFile(vault.file("a.md"), "utf8")).toBe("a");
});

test("create, edit, rename, edit elsewhere and delete each leave a record", async ({
  page,
  vault,
}) => {
  await open(page, vault);
  await page.keyboard.press("ControlOrMeta+n");
  await expect(page.getByRole("textbox", { name: /New name/ })).toBeFocused();
  await page.keyboard.type("Draft");
  await page.keyboard.press("Enter");
  await expect(editor(page)).toBeFocused();
  await page.keyboard.type("hello");
  await expect.poll(() => readFile(vault.file("Draft.md"), "utf8")).toBe("hello");
  await row(page, "Draft").focus();
  await page.keyboard.press("F2");
  await expect(page.getByRole("textbox", { name: /New name/ })).toBeFocused();
  await page.keyboard.type("Final");
  await page.keyboard.press("Enter");
  await expect(tab(page, "Final")).toBeVisible();
  await writeFile(vault.file("Final.md"), "hello from elsewhere");
  await expect(editor(page)).toHaveText("hello from elsewhere");
  await row(page, "Final").focus();
  await page.keyboard.press("Delete");
  await expect(row(page, "Final")).toBeHidden();

  const summary = (await vault.turns()).map(({ actor, state, changes: [change] }) =>
    [actor, state, change?.op, change?.path].join(" "),
  );
  expect(summary).toEqual([
    "human:local completed created Untitled.md",
    "human:local completed renamed Draft.md",
    "human:local completed modified Draft.md",
    "human:local completed renamed Final.md",
    "external completed modified Final.md",
    "human:local completed deleted Final.md",
  ]);
});
