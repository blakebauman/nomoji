import { editor, expect, open, openEach, row, tab, test } from "./app";

test("the strip of icons shows and hides the sidebar's panes", async ({ page, vault }) => {
  await open(page, vault, { "a.md": "a" });
  const icons = page.getByRole("tablist", { name: "Sidebar" });
  const files = icons.getByRole("tab", { name: "Files" });
  await files.click();
  await expect(page.getByRole("tree")).toBeHidden();
  await expect(files).toHaveAttribute("aria-selected", "false");
  await files.click();
  await expect(page.getByRole("tree")).toBeVisible();
  await files.press("ArrowDown");
  await expect(icons.getByRole("tab", { name: "Search" })).toBeFocused();
  await page.getByRole("button", { name: "Settings" }).click();
  await expect(page.getByRole("heading", { name: /^Settings for/ })).toBeVisible();
});

test("the sidebar's width is remembered", async ({ page, vault }) => {
  await open(page, vault, { "a.md": "a" });
  const edge = page.getByRole("separator", { name: "Resize the sidebar" });
  await expect(edge).toHaveAttribute("aria-valuenow", "235");
  await edge.press("ArrowRight");
  await expect(edge).toHaveAttribute("aria-valuenow", "245");
  const box = await edge.boundingBox();
  if (!box) throw new Error("The edge is nowhere");
  await page.mouse.move(box.x + 3, box.y + 200);
  await page.mouse.down();
  await page.mouse.move(box.x + 53, box.y + 200);
  await page.mouse.up();
  await expect(edge).toHaveAttribute("aria-valuenow", "295");
  await page.reload();
  await expect(edge).toHaveAttribute("aria-valuenow", "295");
  await edge.press("End");
  await expect(edge).toHaveAttribute("aria-valuenow", "480");
});

test("open notes are listed, whichever folder they are in", async ({ page, vault }) => {
  await open(page, vault, { "Folder/a.md": "one", "b.md": "two" });
  const list = page.getByRole("navigation", { name: "Files" }).getByRole("listitem");
  await expect(list).toHaveCount(0);
  await row(page, "Folder").click();
  await openEach(page, ["a", "b"]);
  // The tabs list them too, so they are out of the way at first.
  await expect(list).toHaveCount(0);
  await page.getByText("Open notes", { exact: true }).click();
  await expect(list).toHaveText(["a", "b"]);
  await list.getByRole("button", { name: "a" }).click();
  await expect(tab(page, "a")).toHaveAttribute("aria-selected", "true");
  await list.getByRole("button", { name: "b" }).click({ button: "middle" });
  await expect(list).toHaveText(["a"]);
});

test("the outline goes to headings, and keeps up with typing", async ({ page, vault }) => {
  const text = `# First\n\n${"words\n\n".repeat(80)}## **Second** part\n\nend`;
  await open(page, vault, { "a.md": text, "b.md": "nothing" });
  await row(page, "a").click();
  await page.getByRole("tab", { name: "Outline" }).click();
  const headings = page.getByRole("tabpanel", { name: "Outline" }).getByRole("listitem");
  await expect(headings).toHaveText(["First", "Second part"]);
  await headings.getByRole("button", { name: "Second part" }).click();
  await expect(editor(page).getByText("Second")).toBeInViewport();
  await page.keyboard.press("End");
  await page.keyboard.type(" here");
  await expect(headings).toHaveText(["First", "Second part here"]);
  await page.keyboard.press("ControlOrMeta+p");
  await page.keyboard.type("b");
  await page.keyboard.press("Enter");
  await expect(page.getByText("No headings in this note yet.")).toBeVisible();
});

test("only the note shows, until something else is asked for", async ({ page, vault }) => {
  await open(page, vault, { "a.md": "some text" });
  await row(page, "a").click();
  await page.keyboard.press("ControlOrMeta+.");
  await expect(page.getByRole("tree")).toBeHidden();
  await expect(page.getByRole("tablist", { name: "Sidebar" })).toBeHidden();
  await expect(tab(page, "a")).toBeHidden();
  await expect(editor(page)).toBeFocused();
  await page.keyboard.press("ControlOrMeta+.");
  await expect(page.getByRole("tree")).toBeVisible();
  await expect(tab(page, "a")).toBeVisible();

  await page.keyboard.press("ControlOrMeta+.");
  await page.keyboard.press("ControlOrMeta+Shift+F");
  await expect(page.getByRole("searchbox", { name: "Search notes" })).toBeFocused();
  await expect(tab(page, "a")).toBeVisible();
  // That ended it, so hiding the sidebar hides only that.
  await page.keyboard.press("ControlOrMeta+Shift+L");
  await expect(page.getByRole("searchbox", { name: "Search notes" })).toBeHidden();
  await expect(tab(page, "a")).toBeVisible();

  // What showed before comes back.
  await page.keyboard.press("ControlOrMeta+Shift+B");
  await page.keyboard.press("ControlOrMeta+.");
  await expect(page.getByRole("complementary")).toBeHidden();
  await page.keyboard.press("ControlOrMeta+.");
  await expect(page.getByRole("complementary", { name: "Backlinks" })).toBeVisible();
  await expect(page.getByRole("searchbox", { name: "Search notes" })).toBeHidden();
});

test("in a small window, the details come over the note", async ({ page, vault }) => {
  await page.setViewportSize({ width: 480, height: 320 });
  await open(page, vault, { "a.md": "some text" });
  await row(page, "a").click();
  const width = async () => (await page.getByRole("main").boundingBox())?.width;
  const before = await width();
  await page.keyboard.press("ControlOrMeta+Shift+B");
  await expect(page.getByRole("complementary", { name: "Backlinks" })).toBeInViewport({ ratio: 1 });
  expect(await width()).toBe(before);
  // What hides them is still within reach.
  await page.getByRole("button", { name: "About this note" }).click();
  await expect(page.getByRole("complementary")).toBeHidden();
});
