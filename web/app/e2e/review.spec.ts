import { mkdir, readFile, writeFile } from "node:fs/promises";
import type { Page } from "@playwright/test";
import { editor, expect, open, row, type TestVault, tab, test } from "./app";

const read = (path: string) => readFile(path, "utf8");

const pane = (page: Page, name: RegExp | string) =>
  page.getByRole("tablist", { name: "Sidebar" }).getByRole("tab", { name });

const turnView = (page: Page) => page.getByRole("main").getByRole("region").first();

const view = (page: Page, name: string) => page.getByRole("region", { name, exact: true });

/** Types into the active note, at the end, and waits until it is saved. */
async function type(page: Page, vault: TestVault, name: string, text: string) {
  await editor(page).click();
  await page.keyboard.press("ControlOrMeta+End");
  await page.keyboard.type(text);
  await expect.poll(() => read(vault.file(name))).toContain(text.trim());
}

/** Goes to the vault's history. */
async function history(page: Page) {
  await pane(page, "History").click();
  return page.getByRole("tabpanel", { name: "History" }).first();
}

/** A vault where an agent has taken a turn. */
async function withAgentTurn(page: Page, vault: TestVault) {
  await mkdir(vault.path, { recursive: true });
  await writeFile(vault.file("Plan.md"), "First line\nSecond line\nThird line\n");
  await vault.agentTurn({
    intent: "Expand the plan",
    memo: "## What I did\n\nAdded **detail**.",
    writes: [
      { edit: "Plan.md", content: "First line\nBetter second line\nThird line\n" },
      { create: "Sources.md", content: "A source\n" },
    ],
  });
  await open(page, vault);
  await expect(pane(page, "Review, 1 waiting")).toBeVisible();
}

test("finds a turn in a note's history and reverts it", async ({ page, vault }) => {
  await open(page, vault, { "a.md": "one\n", "b.md": "" });
  await row(page, "a").click();
  await type(page, vault, "a.md", "two");
  await page.keyboard.press("ControlOrMeta+Shift+H");
  const details = page.getByRole("complementary", { name: "History" });
  await expect(details.getByRole("button")).toHaveText(/Edited a/);
  await details.getByRole("button").click();
  const turn = view(page, "Edited a");
  await expect(turn.getByRole("insertion")).toHaveText("two");
  await turn.getByRole("button", { name: "Revert" }).click();
  await expect(turn).toContainText("reverted");
  await expect(turn.getByRole("button", { name: "Revert" })).toBeHidden();
  expect(await read(vault.file("a.md"))).toBe("one\n");
  await expect(details.getByRole("button")).toHaveText([/Undid a turn/, /Edited a/]);

  // The revert can be undone too.
  await details.getByRole("button").first().click();
  await view(page, "Undid a turn: edited a").getByRole("button", { name: "Revert" }).click();
  await expect.poll(() => read(vault.file("a.md"))).toBe("one\ntwo");
  await page.keyboard.press("Escape");
  await expect(editor(page)).toHaveText("onetwo");
  await expect(tab(page, "a")).toHaveAttribute("aria-selected", "true");
});

test("reverting a move takes its tab along", async ({ page, vault }) => {
  await open(page, vault, { "a.md": "text" });
  await row(page, "a").click();
  await row(page, "a").press("F2");
  await page.getByRole("textbox", { name: /name/i }).fill("b");
  await page.keyboard.press("Enter");
  await expect(tab(page, "b")).toBeVisible();
  const list = await history(page);
  await list.getByRole("button", { name: "Renamed a to b" }).click();
  await view(page, "Renamed a to b").getByRole("button", { name: "Revert" }).click();
  await expect(tab(page, "a")).toBeVisible();
  await expect(tab(page, "b")).toBeHidden();
  await tab(page, "a").click();
  await type(page, vault, "a.md", " more");
});

test("the user settles a conflict", async ({ page, vault }) => {
  await open(page, vault, { "a.md": "top\nold\nend\n" });
  await row(page, "a").click();
  await editor(page).click();
  // Two turns on the same line: changing notes ends the first.
  for (const [index, text] of ["turn", "later"].entries()) {
    await page.keyboard.press("ControlOrMeta+A");
    await page.keyboard.insertText(`top\n${text}\nend\n`);
    await expect.poll(() => read(vault.file("a.md"))).toContain(text);
    if (index === 0) {
      await page.getByRole("button", { name: "Close a" }).click();
      await row(page, "a").click();
      await editor(page).click();
    }
  }
  const list = await history(page);
  await expect(list.getByRole("button")).toHaveCount(2);
  await list.getByRole("button").last().click();
  const turn = view(page, "Edited a");
  await turn.getByRole("button", { name: "Revert" }).click();
  await expect(turn).toContainText("1 file needs a choice");
  const confirm = turn.getByRole("button", { name: "Revert turn" });
  await expect(confirm).toBeDisabled();
  expect(await read(vault.file("a.md"))).toBe("top\nlater\nend\n");
  await turn.getByRole("radio", { name: "Write it myself" }).check();
  await expect(turn.getByRole("textbox", { name: "Your version" })).toHaveValue("later");
  await turn.getByRole("textbox", { name: "Your version" }).fill("old\nlater");
  await confirm.click();
  await expect(turn).toContainText("reverted");
  expect(await read(vault.file("a.md"))).toBe("top\nold\nlater\nend\n");
  await tab(page, "a").click();
  await expect(editor(page)).toContainText("old");
});

test("cancelling a conflict changes nothing", async ({ page, vault }) => {
  await open(page, vault, {});
  await page.getByRole("button", { name: "New note" }).first().click();
  await page.keyboard.press("Enter");
  await type(page, vault, "Untitled.md", "text");
  const list = await history(page);
  await list.getByRole("button", { name: "Created Untitled" }).click();
  const turn = view(page, "Created Untitled");
  await turn.getByRole("button", { name: "Revert" }).click();
  await expect(turn).toContainText("was created by this turn, and has changed since");
  await turn.getByRole("button", { name: "Cancel" }).click();
  await expect(turn.getByRole("button", { name: "Revert" })).toBeVisible();
  await turn.getByRole("button", { name: "Revert" }).click();
  await turn.getByRole("radio", { name: "Move it to the trash" }).check();
  await turn.getByRole("button", { name: "Revert turn" }).click();
  await expect(row(page, "Untitled")).toBeHidden();
  await expect(turn).toContainText("reverted");
});

test("an agent's turn is reviewed and accepted", async ({ page, vault }) => {
  await withAgentTurn(page, vault);
  await row(page, "Plan").click();
  const marked = editor(page).locator(".cm-agent");
  await expect(marked).toHaveText("Better second line");
  await expect(marked).toHaveAttribute("title", "Written by researcher, not reviewed yet");
  // The mark stays with its line.
  await editor(page).click();
  await page.keyboard.press("ControlOrMeta+Home");
  await page.keyboard.type("New top\n");
  await expect.poll(() => read(vault.file("Plan.md"))).toMatch(/^New top\n/);
  await expect(marked).toHaveText("Better second line");

  await page.keyboard.press("ControlOrMeta+Shift+E");
  await page
    .getByRole("tabpanel", { name: /^Review/ })
    .getByRole("button")
    .click();
  const turn = view(page, "Expand the plan");
  await expect(turn.getByRole("article")).toContainText("Added detail.");
  await expect(turn.getByRole("insertion")).toHaveText(["Better second line", "A source"]);
  await expect(turn.getByRole("deletion")).toHaveText("Second line");
  await turn.getByRole("button", { name: "Accept" }).click();
  await expect(pane(page, "Review")).toHaveAccessibleName("Review");
  await expect(turn.getByRole("button", { name: "Accept" })).toBeHidden();
  await tab(page, "Plan").click();
  await expect(editor(page)).toContainText("Better second line");
  await expect(marked).toHaveCount(0);
});

test("an agent's turn is reverted as a unit", async ({ page, vault }) => {
  await withAgentTurn(page, vault);
  await row(page, "Plan").click();
  await row(page, "Sources").click();
  await pane(page, /Review/).click();
  await page.getByRole("button", { name: /Expand the plan/ }).click();
  const turn = turnView(page);
  await turn.getByRole("button", { name: "Revert" }).click();
  await expect(turn).toContainText("reverted");
  expect(await read(vault.file("Plan.md"))).toBe("First line\nSecond line\nThird line\n");
  await expect(tab(page, "Sources")).toBeHidden();
  await expect(page.getByText("Nothing to review")).toBeVisible();
  // It is still there to look at.
  await expect(turn.getByRole("insertion").first()).toHaveText("Better second line");
});

test("a reply waits for the agent", async ({ page, vault }) => {
  await withAgentTurn(page, vault);
  await pane(page, /Review/).click();
  await page.getByRole("button", { name: /Expand the plan/ }).click();
  const turn = turnView(page);
  await turn.getByRole("button", { name: "Reply" }).click();
  await page.keyboard.type("Add prices");
  await turn.getByRole("button", { name: "Send reply" }).click();
  await expect(turn).toContainText("Your reply, waiting for researcher: Add prices");
  await expect(page.getByRole("button", { name: /Expand the plan/ })).toContainText("Replied");
  await page.reload();
  await pane(page, /Review/).click();
  await expect(page.getByRole("button", { name: /Expand the plan/ })).toContainText("Replied");
});
