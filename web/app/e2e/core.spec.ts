import { writeFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import type { commands, events } from "@nomoji/ipc";
import { expect, test } from "./app";

/** The generated bindings, as the page sees them. */
interface Ipc {
  commands: typeof commands;
  events: typeof events;
}

test("commands, errors and events reach the page from the real core", async ({ page, vault }) => {
  await writeFile(vault.file("a.md"), "one");
  await page.goto("/");
  // Vite serves files outside the app's folder under `/@fs/`.
  const file = fileURLToPath(new URL("../../ipc/src/bindings.ts", import.meta.url));
  const url = `/@fs/${file.replaceAll("\\", "/").replace(/^\//, "")}`;
  const ipc = await page.evaluateHandle<Ipc>(`import(${JSON.stringify(url)})`);

  const opened = await ipc.evaluate(
    ({ commands }, path) => commands.openVault(path, false),
    vault.path,
  );
  expect(opened.status).toBe("ok");

  const missing = await ipc.evaluate(({ commands }) => commands.openNote("missing.md"));
  expect(missing).toMatchObject({ status: "error", error: { kind: "notFound" } });

  const changed = ipc.evaluate(
    ({ events }) =>
      new Promise<string[]>((resolve) => {
        events.vaultChanged.listen((event) => resolve(event.payload.paths));
      }),
  );
  // Let the listener register before changing anything.
  await ipc.evaluate(({ commands }) => commands.appInfo());
  await writeFile(vault.file("a.md"), "two");
  expect(await changed).toEqual(["a.md"]);

  const turns = await vault.turns();
  expect(turns).toMatchObject([
    { actor: "external", state: "completed", changes: [{ op: "modified", path: "a.md" }] },
  ]);
});
