import { cp, mkdir, readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";
import type { Page } from "@playwright/test";
import { editor, expect, open, panel, row, type TestVault, tab, test } from "./app";

const WORD_COUNT = join(import.meta.dirname, "../../plugins/word-count/dist/word-count");

async function addPlugin(vault: TestVault, id: string, main: string) {
  const folder = vault.file(`.nomoji/plugins/${id}`);
  await mkdir(folder, { recursive: true });
  const manifest = { id, name: "Sample", version: "1.2.3", apiVersion: 1 };
  await writeFile(join(folder, "manifest.json"), JSON.stringify(manifest));
  await writeFile(join(folder, "main.js"), main);
}

async function command(page: Page, name: string) {
  await page.keyboard.press("ControlOrMeta+Shift+P");
  await page.getByRole("combobox").fill(name);
  await page.getByRole("option", { name }).first().click();
}

/** Opens the settings where plugins are. */
async function settings(page: Page) {
  await page.keyboard.press("ControlOrMeta+,");
  await page.getByRole("tab", { name: "Plugins" }).click();
}

async function switchOn(page: Page, name: string) {
  await settings(page);
  await page.getByRole("checkbox", { name }).click();
  await page.getByRole("button", { name: `Switch on ${name}` }).click();
  await expect(page.getByRole("checkbox", { name })).toBeChecked();
}

const status = (page: Page) => page.getByRole("contentinfo", { name: "Status bar" });

test("word-count counts words, for the user and for agents", async ({ page, vault }) => {
  await cp(WORD_COUNT, vault.file(".nomoji/plugins/word-count"), { recursive: true });
  await open(page, vault, {
    "a.md": "---\nx: y\n---\none two",
    "b.md": "one",
    "Private/c.md": "x",
  });
  await row(page, "a").click();
  await switchOn(page, "Word count");
  await tab(page, "a").click();
  await expect(status(page)).toHaveText("2 words");
  await editor(page).press("ControlOrMeta+End");
  await page.keyboard.type(" three");
  await expect(status(page)).toHaveText("3 words");
  await row(page, "b").click();
  await expect(status(page)).toHaveText("1 word");

  // It stays on.
  await expect.poll(() => readFile(vault.file("a.md"), "utf8")).toContain("three");
  await page.reload();
  await row(page, "b").click();
  await expect(status(page)).toHaveText("1 word");

  await page.keyboard.press("ControlOrMeta+Shift+A");
  await page.getByRole("button", { name: "New agent" }).click();
  await page.getByRole("textbox", { name: "Name" }).fill("Reader");
  await page.getByRole("radio", { name: "Another program" }).check();
  await page.getByRole("textbox", { name: "Notes it can read" }).fill("*.md");
  await page.getByRole("button", { name: "Add agent" }).click();
  await page.getByRole("button", { name: "Connect a program" }).click();
  const connecting = page.getByRole("region", { name: "Connecting" });
  await expect(connecting).toContainText("Authorization");
  const shown = await connecting.textContent();
  const [, url, token] = /(http:\S+)\s+Authorization: Bearer (\w+)/.exec(shown ?? "") ?? [];
  const ask = async (method: string, params: object) => {
    const response = await fetch(url ?? "", {
      method: "POST",
      headers: {
        Authorization: `Bearer ${token}`,
        Accept: "application/json, text/event-stream",
        "Content-Type": "application/json",
      },
      body: JSON.stringify({ jsonrpc: "2.0", id: 1, method, params }),
    });
    return (await response.json()).result;
  };
  const count = async (path: string) => {
    const name = "word-count__count_words";
    const result = await ask("tools/call", { name, arguments: { path } });
    return JSON.parse(result.content[0].text);
  };
  const names = async () =>
    (await ask("tools/list", {})).tools.map(({ name }: { name: string }) => name);
  expect(await names()).not.toContain("word-count__count_words");
  expect((await count("a.md")).error).toBe("noSuchTool");
  await page.getByRole("main").getByRole("button", { name: "Settings" }).click();
  await page.getByRole("checkbox", { name: "tools that plugins add" }).check();
  await page.getByRole("button", { name: "Save" }).click();
  await expect.poll(names).toContain("word-count__count_words");
  expect(await count("a.md")).toEqual({ words: 3 });
  // It reads only what the agent may.
  expect((await count("Private/c.md")).error).toBe("pluginFailed");
});

const EVERYTHING = `
export default {
  start(api) {
    const { view } = api.editor.codemirror;
    const status = api.statusBar.add({ text: "started", run: () => status.set("clicked") });
    api.commands.add({ id: "hello", name: "Say hello", shortcut: "Mod+Shift+Y", run: () => status.set("hello") });
    // The app's own comes first.
    api.commands.add({ id: "rude", name: "Be rude", shortcut: "Mod+P", run: () => status.set("rude") });
    api.commands.add({ id: "fail", name: "Fail", run: () => { throw new Error("oh no"); } });
    api.ribbon.add({ name: "Ring", icon: "M4 4h16", run: () => status.set("rung") });
    api.sidebar.add({ name: "Contents", icon: "M4 4h16", show: (element) => {
      element.textContent = api.notes.list().join(", ");
      return () => status.set("hidden");
    } });
    api.settings.add({ name: "Sample", show: (element) => {
      const input = document.createElement("input");
      input.ariaLabel = "Greeting";
      api.data.load().then((kept) => { input.value = kept?.greeting ?? "none"; });
      input.onchange = () => api.data.save({ greeting: input.value });
      element.append(input);
    } });
    api.editor.extend(view.EditorView.contentAttributes.of({ "data-sample": "yes" }));
    api.editor.drawCode("dot", (source, element) => { element.textContent = "drawn " + source; });
    api.editor.process((element, kind) => { element.dataset.seen = kind; });
    api.commands.add({ id: "shout", name: "Shout", run: () => api.notes.change(
      { scope: ["*.md"], intent: "Shout everything", memo: "Made it loud." },
      async (turn) => {
        for (const path of api.notes.list()) await turn.edit(path, (text) => text.toUpperCase());
        await turn.create("New.md", "new");
      },
    ) });
    api.commands.add({ id: "stray", name: "Stray", run: () => api.notes.change(
      { scope: ["x/*.md"], intent: "Stray" }, (turn) => turn.create("New.md", "new"),
    ) });
  },
};
`;

test("plugins add to the app until they are switched off", async ({ page, vault }) => {
  await addPlugin(vault, "sample", EVERYTHING);
  const note = "first\n\n```dot\na -> b\n```\n\n| t |\n| - |\n| 1 |\n";
  await open(page, vault, { "a.md": note });
  await row(page, "a").click();
  await expect(status(page)).toBeHidden();
  await switchOn(page, "Sample");
  await expect(status(page)).toHaveText("started");
  await status(page).getByRole("button").click();
  await expect(status(page)).toHaveText("clicked");

  // Settings
  await page.getByRole("tab", { name: "Sample" }).click();
  const greeting = page.getByRole("textbox", { name: "Greeting" });
  await expect(greeting).toHaveValue("none");
  await greeting.fill("hi");
  await greeting.press("Tab");
  await page.getByRole("tab", { name: "Plugins" }).click();
  await page.getByRole("tab", { name: "Sample" }).click();
  await expect(greeting).toHaveValue("hi");

  // Editor
  await tab(page, "a").click();
  await expect(editor(page)).toHaveAttribute("data-sample", "yes");
  await expect(panel(page).getByText("drawn a -> b")).toBeVisible();
  await expect(
    panel(page).locator("table").locator("xpath=ancestor-or-self::*[@data-seen='table']"),
  ).toBeVisible();

  // Commands, the ribbon and the sidebar
  await page.keyboard.press("ControlOrMeta+Shift+Y");
  await expect(status(page)).toHaveText("hello");
  await page.keyboard.press("ControlOrMeta+P");
  await expect(page.getByRole("dialog")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(status(page)).toHaveText("hello");
  await page.getByRole("button", { name: "Ring" }).click();
  await expect(status(page)).toHaveText("rung");
  await page.getByRole("tab", { name: "Contents" }).click();
  await expect(page.getByRole("tabpanel", { name: "Contents" })).toHaveText("a.md");
  await page.getByRole("tab", { name: "Files" }).click();
  await expect(status(page)).toHaveText("hidden");
  await command(page, "Sample: Fail");
  await expect(page.getByRole("alert")).toContainText("The plugin Sample failed: oh no");
  await page.getByRole("button", { name: "Dismiss" }).click();

  await settings(page);
  await page.getByRole("checkbox", { name: "Sample" }).uncheck();
  await expect(status(page)).toBeHidden();
  await expect(page.getByRole("tab", { name: "Contents" })).toBeHidden();
  await expect(page.getByRole("button", { name: "Ring" })).toBeHidden();
  await expect(page.getByRole("tab", { name: "Sample" })).toBeHidden();
  await tab(page, "a").click();
  await expect(editor(page)).not.toHaveAttribute("data-sample");
  await expect(panel(page).getByText("drawn")).toBeHidden();
  await expect(panel(page).locator("table")).toBeVisible();
  await expect(panel(page).locator("[data-seen]")).toHaveCount(0);
});

test("what a plugin changes is in a turn that can be reverted", async ({ page, vault }) => {
  await addPlugin(vault, "sample", EVERYTHING);
  await open(page, vault, { "a.md": "first\n", "b.md": "second\n" });
  await row(page, "a").click();
  await switchOn(page, "Sample");
  await tab(page, "a").click();
  await editor(page).press("ControlOrMeta+End");
  await page.keyboard.type("typed");
  await command(page, "Sample: Shout");
  await expect(editor(page)).toContainText("FIRST");
  await expect(editor(page)).toContainText("TYPED");
  await expect(row(page, "New")).toBeVisible();
  expect(await readFile(vault.file("b.md"), "utf8")).toBe("SECOND\n");
  await editor(page).press("ControlOrMeta+End");
  await page.keyboard.type(" more");
  await expect.poll(() => readFile(vault.file("a.md"), "utf8")).toContain("TYPED more");
  await page.keyboard.press("ControlOrMeta+z");

  await page.keyboard.press("ControlOrMeta+Shift+E");
  await page.getByRole("button", { name: /Shout everything/ }).click();
  await expect(page.getByRole("main")).toContainText("The plugin sample");
  await expect(page.getByRole("article", { name: "Memo" })).toContainText("Made it loud.");
  await page.getByRole("main").getByRole("button", { name: "Revert" }).click();
  await expect.poll(() => readFile(vault.file("b.md"), "utf8")).toBe("second\n");

  await command(page, "Sample: Stray");
  await expect(page.getByRole("alert")).toContainText("The plugin Sample failed");
  await expect
    .poll(async () => (await vault.turns()).at(-1))
    .toMatchObject({
      actor: "agent:plugin:sample",
      state: "abandoned",
      changes: [],
    });
});

test("a plugin whose files change is off until the user allows it again", async ({
  page,
  vault,
}) => {
  const plugin = (text: string) =>
    addPlugin(
      vault,
      "sample",
      `export default { start: (api) => { api.statusBar.add({ text: "${text}" }); } };`,
    );
  await plugin("old");
  await open(page, vault);
  await switchOn(page, "Sample");
  await expect(status(page)).toHaveText("old");
  await plugin("new");
  await page.getByRole("button", { name: "Look for plugins again" }).click();
  await expect(page.getByText("Its files have changed")).toBeVisible();
  await expect(status(page)).toBeHidden();
  await page.reload();
  await expect(page.getByRole("tree")).toBeVisible();
  await expect(status(page)).toBeHidden();
  await settings(page);
  const box = page.getByRole("checkbox", { name: "Sample" });
  await box.click();
  await page.getByRole("button", { name: "Cancel" }).click();
  await expect(box).not.toBeChecked();
  await switchOn(page, "Sample");
  await expect(status(page)).toHaveText("new");
});

test("a plugin that can't start says why, and one that hangs the app is switched off", async ({
  page,
  vault,
}) => {
  await addPlugin(vault, "sample", `export default { start() { throw new Error("no luck"); } };`);
  await open(page, vault, { "a.md": "x" });
  await settings(page);
  await page.getByRole("checkbox", { name: "Sample" }).click();
  await page.getByRole("button", { name: "Switch on Sample" }).click();
  await expect(page.getByText("It couldn't start: no luck")).toBeVisible();

  // As it would be if the app had been closed while the plugin was starting.
  await page.evaluate(
    (path) => {
      localStorage.setItem("plugin-starting", JSON.stringify({ vault: path, id: "sample" }));
    },
    await page.evaluate(() =>
      Reflect.get(window, "__coreInvoke")("current_vault", {}).then(
        (result: { ok: { path: string } }) => result.ok.path,
      ),
    ),
  );
  await page.reload();
  await expect(page.getByRole("alert")).toContainText("so it's off now");
  await settings(page);
  await expect(page.getByRole("checkbox", { name: "Sample" })).not.toBeChecked();
});
