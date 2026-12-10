import { mkdir, mkdtemp, readFile, realpath, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { basename, join } from "node:path";
import { editor, expect, open, row, tab, test } from "./app";

test("finds and opens a note from the keyboard", async ({ page, vault }) => {
  await open(page, vault, { "Work/Atlas.md": "maps", "Beta.md": "b", "Gamma.md": "g" });
  await page.keyboard.press("ControlOrMeta+p");
  const find = page.getByRole("combobox", { name: "Find a note" });
  await expect(find).toBeFocused();
  await expect(page.getByRole("option")).toHaveCount(3);
  await page.keyboard.press("ArrowUp");
  await expect(page.getByRole("option").last()).toHaveAttribute("aria-selected", "true");
  await page.keyboard.type("nothing like it");
  await expect(page.getByRole("option")).toHaveText(["Create “nothing like it”"]);
  await find.fill("work atl");
  await expect(page.getByRole("option").first()).toContainText("Atlas");
  await page.keyboard.press("Enter");

  await expect(find).toBeHidden();
  await expect(tab(page, "Atlas")).toHaveAttribute("aria-selected", "true");
  await expect(editor(page)).toBeFocused();
});

test("Escape closes the switcher and changes nothing", async ({ page, vault }) => {
  await open(page, vault, { "a.md": "a" });
  await row(page, "a").click();
  await expect(editor(page)).toBeFocused();
  await page.keyboard.press("ControlOrMeta+p");
  await expect(page.getByRole("combobox", { name: "Find a note" })).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(editor(page)).toBeFocused();
});

test("switching vaults saves first, and a recent vault opens again", async ({ page, vault }) => {
  await open(page, vault, { "a.md": "" });
  await row(page, "a").click();
  await expect(editor(page)).toBeFocused();
  await page.keyboard.type("typed");
  await page.getByRole("button", { name: /^Vault:/ }).click();
  await page.getByRole("menuitem", { name: "Close vault" }).click();
  await expect(page.getByRole("heading", { name: "Open a vault" })).toBeVisible();

  await page.getByRole("button", { name: basename(vault.path) }).click();
  await row(page, "a").click();
  await expect(editor(page)).toHaveText("typed");
  expect(await vault.turns()).toMatchObject([
    { actor: "human:local", state: "completed", changes: [{ op: "modified", path: "a.md" }] },
  ]);
});

test("creates a note from the switcher", async ({ page, vault }) => {
  await open(page, vault, { "a.md": "a" });
  await page.keyboard.press("ControlOrMeta+p");
  await page.keyboard.type("Ideas/New thing");
  await page.keyboard.press("Enter");
  await expect(tab(page, "New thing")).toBeVisible();
  await expect(editor(page)).toBeFocused();
  await page.keyboard.type("hello");
  await expect.poll(() => readFile(vault.file("Ideas/New thing.md"), "utf8")).toBe("hello");
  await page.keyboard.press("ControlOrMeta+p");
  await page.keyboard.type("A");
  // A note that already has the name is opened and not made again.
  await expect(page.getByText("Create")).toBeHidden();
});

test("the switcher can be reopened at once", async ({ page, vault }) => {
  await open(page, vault, { "a.md": "" });
  for (let count = 0; count < 10; count++) {
    await page.keyboard.press("ControlOrMeta+p");
    await expect(page.getByRole("combobox", { name: "Find a note" })).toBeFocused();
    await page.keyboard.press("Escape");
  }
});

test("opening the last vault at launch can be cancelled", async ({ page, vault, config }) => {
  await writeFile(join(config, "recent-vaults.json"), JSON.stringify([vault.path]));
  // Opening a small folder is too fast to see, so hold it until it is cancelled.
  await page.addInitScript(() => {
    const real = Reflect.get(window, "__coreInvoke");
    let cancel = () => {};
    Object.assign(window, {
      __coreInvoke(cmd: string, args: unknown) {
        if (cmd === "cancel_open") cancel();
        if (cmd !== "open_vault") return real(cmd, args);
        return new Promise((resolve) => {
          cancel = () => resolve({ error: { kind: "cancelled", message: "cancelled" } });
        });
      },
    });
  });
  await page.goto("/");
  await expect(page.getByRole("progressbar")).toBeVisible();
  await page.getByRole("button", { name: "Cancel" }).click();
  await expect(page.getByRole("heading", { name: "Open a vault" })).toBeVisible();
  await expect(page.getByRole("button", { name: vault.path })).toBeVisible();
});

test("the last vault opens again at launch", async ({ page, vault, config }) => {
  await writeFile(join(config, "recent-vaults.json"), JSON.stringify([vault.path, "/not/there"]));
  await writeFile(vault.file("a.md"), "");
  await page.goto("/");
  await expect(row(page, "a")).toBeVisible();
});

test("a vault that fails to open at launch leaves the others to choose", async ({
  page,
  vault,
  config,
}) => {
  // Where the history should go, so that this folder cannot be a vault.
  const broken = join(config, "Broken");
  await mkdir(broken);
  await writeFile(join(broken, ".nomoji"), "");
  await writeFile(join(config, "recent-vaults.json"), JSON.stringify([broken, vault.path]));
  await writeFile(vault.file("a.md"), "");
  await page.goto("/");
  await expect(page.getByRole("alert")).toBeVisible();
  await page.getByRole("button", { name: vault.path }).click();
  await expect(row(page, "a")).toBeVisible();
});

test("switching vaults saves first and takes nothing along", async ({ page, vault, config }) => {
  const other = await mkdtemp(join(await realpath(tmpdir()), "nomoji-other-"));
  try {
    // The same name in both, to catch a save that lands in the wrong one.
    await writeFile(join(other, "a.md"), "other");
    await writeFile(
      join(config, "recent-vaults.json"),
      JSON.stringify([other, await realpath(vault.path)]),
    );
    await writeFile(vault.file("a.md"), "");
    await page.goto("/");
    await row(page, "a").click();
    await editor(page).press("ControlOrMeta+End");
    await page.keyboard.type("!");
    await page.getByRole("button", { name: /^Vault:/ }).click();
    await page.getByRole("menuitem", { name: basename(vault.path) }).click();
    await expect(page.getByRole("button", { name: /^Vault: nomoji-(?!other)/ })).toBeVisible();
    await expect(page.getByRole("tab")).toHaveCount(0);
    expect(await readFile(join(other, "a.md"), "utf8")).toBe("other!");
    await row(page, "a").click();
    await editor(page).press("x");
    await expect.poll(() => readFile(vault.file("a.md"), "utf8")).toBe("x");
    expect(await readFile(join(other, "a.md"), "utf8")).toBe("other!");
    const saved = JSON.parse(await readFile(join(config, "recent-vaults.json"), "utf8"));
    expect(saved).toHaveLength(2);
    expect(saved[0]).toBe(await realpath(vault.path));
  } finally {
    await rm(other, { recursive: true, force: true, maxRetries: 5 });
  }
});

test("a vault with unsaved changes in conflict stays open", async ({ page, vault, config }) => {
  const other = join(config, "Other");
  await mkdir(other);
  await writeFile(join(config, "recent-vaults.json"), JSON.stringify([vault.path, other]));
  await writeFile(vault.file("a.md"), "base");
  await page.goto("/");
  await row(page, "a").click();
  await editor(page).press("ControlOrMeta+End");
  await page.keyboard.type(" mine");
  await writeFile(vault.file("a.md"), "theirs");
  await expect(page.getByRole("alert")).toContainText("Another program changed");
  await page.getByRole("button", { name: /^Vault:/ }).click();
  await page.getByRole("menuitem", { name: "Other", exact: true }).click();
  await expect(page.getByText("the vault is still open")).toBeVisible();
  await expect(editor(page)).toHaveText("base mine");
});
