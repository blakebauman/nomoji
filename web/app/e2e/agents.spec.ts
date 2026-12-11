import { readFile } from "node:fs/promises";
import { createServer, type Server } from "node:http";
import type { AddressInfo } from "node:net";
import type { Page } from "@playwright/test";
import { editor, expect, open, row, type TestVault, test } from "./app";

const read = (path: string) => readFile(path, "utf8");

const pane = (page: Page, name: string) =>
  page.getByRole("tablist", { name: "Sidebar" }).getByRole("tab", { name: new RegExp(`^${name}`) });

async function addAgent(page: Page, name: string, change: string, setUp: () => Promise<void>) {
  await pane(page, "Agents").click();
  await page.getByRole("button", { name: "New agent" }).click();
  await page.getByRole("textbox", { name: "Name" }).fill(name);
  await setUp();
  await page.getByRole("textbox", { name: "Notes it can change" }).fill(change);
  await page.getByRole("button", { name: "Add agent" }).click();
  await expect(page.getByRole("heading", { name })).toBeFocused();
}

/** Adds an agent that is another program. Returns a way for it to call tools. */
async function connect(page: Page, name: string, change: string) {
  await addAgent(page, name, change, () =>
    page.getByRole("radio", { name: "Another program" }).check(),
  );
  await page.getByRole("button", { name: "Connect a program" }).click();
  const connecting = page.getByRole("region", { name: "Connecting" });
  await expect(connecting).toContainText("Authorization");
  const shown = await connecting.textContent();
  const [, url, token] = /(http:\S+)\s+Authorization: Bearer (\w+)/.exec(shown ?? "") ?? [];
  if (!url || !token) throw new Error(`no address in ${shown}`);
  return async (tool: string, given: object) => {
    const response = await fetch(url, {
      method: "POST",
      headers: {
        Authorization: `Bearer ${token}`,
        Accept: "application/json, text/event-stream",
        "Content-Type": "application/json",
      },
      body: JSON.stringify({
        jsonrpc: "2.0",
        id: 1,
        method: "tools/call",
        params: { name: tool, arguments: given },
      }),
    });
    const { result } = await response.json();
    return JSON.parse(result.content[0].text);
  };
}

test("a connected agent takes a turn, which the user allows, reviews and reverts", async ({
  page,
  vault,
}) => {
  const before = "# Plan\r\n\r\nMine.\r\nNo newline at the end";
  await open(page, vault, { "Plan.md": before, "Private/Secret.md": "x" });
  const call = await connect(page, "Researcher", "*.md");
  expect((await call("create_note", { path: "New.md", content: "" })).error).toBe("noTurn");
  await call("request_turn", { scope: ["*.md"], intent: "Improve the plan" });
  expect(await call("create_note", { path: "New.md", content: "new\n" })).toEqual({ done: true });
  expect(
    (await call("edit_note", { path: "Private/Secret.md", expected_hash: "", edits: [] })).error,
  ).toBeTruthy();
  await pane(page, "Files").click();
  await expect(row(page, "New")).toBeVisible();

  const { hash } = await call("read_note", { path: "Plan.md" });
  const edits = [{ find: "Mine.", replace: "Better." }];
  const { waiting } = await call("edit_note", { path: "Plan.md", expected_hash: hash, edits });
  expect(waiting).toBeTruthy();
  await expect(pane(page, "Agents, 1 waiting")).toBeVisible();
  const approval = page.getByRole("region", { name: "Wants to edit Plan" });
  await expect(approval.getByRole("insertion")).toHaveText("Better.");
  // The user can go on working meanwhile.
  await page.keyboard.press("ControlOrMeta+n");
  await expect(editor(page)).toBeVisible();
  expect(await read(vault.file("Plan.md"))).toBe(before);
  // Even with only the note showing, something says that an agent waits.
  await page.keyboard.press("ControlOrMeta+.");
  await expect(page.getByRole("tree")).toBeHidden();
  await expect(pane(page, "Agents, 1 waiting")).toBeVisible();
  await page.keyboard.press("ControlOrMeta+Shift+A");
  await approval.getByRole("button", { name: "Allow", exact: true }).click();
  await expect(approval).toBeHidden();
  expect(await call("check_request", { request: waiting })).toMatchObject({ done: true });
  expect(await read(vault.file("Plan.md"))).toBe(before.replace("Mine.", "Better."));
  await call("complete_turn", { memo: "Improved it." });

  await pane(page, "Review, 1 waiting").click();
  await page.getByRole("button", { name: /Improve the plan/ }).click();
  await expect(page.getByRole("article", { name: "Memo" })).toContainText("Improved it.");
  await page.getByRole("main").getByRole("button", { name: "Revert" }).click();
  await expect.poll(() => read(vault.file("Plan.md"))).toBe(before);
  await pane(page, "Files").click();
  await expect(row(page, "Plan")).toBeVisible();
  await expect(row(page, "New")).toBeHidden();

  // Once it may not connect, it cannot.
  await pane(page, "Agents").click();
  await page.getByRole("button", { name: /Researcher/ }).click();
  await page.getByRole("button", { name: "Disconnect" }).click();
  await expect(page.getByRole("button", { name: "Connect a program" })).toBeVisible();
  await expect(call("get_tags", {})).rejects.toThrow();
});

test("the user denies a change, and stops an agent", async ({ page, vault }) => {
  await open(page, vault, { "Plan.md": "Mine.\n" });
  const call = await connect(page, "Researcher", "**");
  const { turn } = await call("request_turn", { scope: ["**"], intent: "Tidy up" });
  const { waiting } = await call("delete_note", { path: "Plan.md" });
  await page.getByRole("button", { name: "Deny" }).click();
  expect((await call("check_request", { request: waiting })).error).toBe("denied");
  await page.getByRole("button", { name: "Stop" }).click();
  await expect(page.getByRole("button", { name: "Stop" })).toBeHidden();
  expect((await call("create_note", { path: "a.md", content: "" })).error).toBe("noTurn");
  expect(turn).toBeTruthy();
  expect(await read(vault.file("Plan.md"))).toBe("Mine.\n");
});

/** Stands in for a model: gives each of `replies` once, then never answers again. */
async function withModel(
  replies: { text: string; calls?: [string, object][] }[],
  use: (url: string, bodies: { headers: object; body: string }[]) => Promise<void>,
) {
  const received: { headers: object; body: string }[] = [];
  const server: Server = createServer(async (request, response) => {
    let body = "";
    for await (const chunk of request) body += chunk;
    received.push({ headers: request.headers, body });
    const reply = replies.shift();
    if (!reply) return;
    const calls = (reply.calls ?? []).map(([name, given], index) => {
      return { id: `${index}`, function: { name, arguments: JSON.stringify(given) } };
    });
    const message = { content: reply.text, tool_calls: calls };
    const usage = { prompt_tokens: 1000, completion_tokens: 500 };
    response.end(JSON.stringify({ choices: [{ message }], usage }));
  });
  await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve));
  const { port } = server.address() as AddressInfo;
  try {
    await use(`http://127.0.0.1:${port}/v1`, received);
  } finally {
    server.closeAllConnections();
    server.close();
  }
}

function addModel(page: Page, vault: TestVault, url: string) {
  return open(page, vault, { "Plan.md": "Mine.\n" }).then(() =>
    addAgent(page, "Helper", "**", async () => {
      await page.getByRole("combobox", { name: "Provider" }).selectOption("compatible");
      await page.getByRole("textbox", { name: "Address" }).fill(url);
      await page.getByRole("textbox", { name: "Model" }).fill("small");
    }),
  );
}

test("an agent works on what the user asks, and hands over", async ({ page, vault }) => {
  const replies = [
    { text: "On it.", calls: [["request_turn", { scope: ["**"], intent: "Add sources" }]] },
    {
      text: "",
      calls: [
        ["create_note", { path: "Sources.md", content: "A source\n" }],
        ["complete_turn", { memo: "Added sources." }],
      ],
    },
  ] as { text: string; calls: [string, object][] }[];
  await withModel(replies, async (url, received) => {
    await addModel(page, vault, url);
    await page.getByLabel(/^Key for/).fill("secret-key");
    await page.getByRole("button", { name: "Save key" }).click();
    await page.getByRole("alert").getByRole("button", { name: "Dismiss" }).click();
    await page.getByRole("textbox", { name: "What should Helper do?" }).fill("Find sources");
    await page.keyboard.press("ControlOrMeta+Enter");
    const run = page.getByRole("article", { name: "Find sources" });
    await expect(run.getByRole("status")).toHaveText("Done");
    await expect(run).toContainText("Added sources.");
    await run.getByRole("group").click();
    await expect(run).toContainText("On it.");
    await expect(run).toContainText("3,000 tokens, sent 2 requests");
    await expect(run).toContainText(`Asked its model at ${new URL(url).host}`);
    expect(received[0]?.headers).toMatchObject({ authorization: "Bearer secret-key" });
    expect(await read(vault.file(".nomoji/agents.json"))).not.toContain("secret-key");
    expect(await read(vault.file("Sources.md"))).toBe("A source\n");
    await expect(row(page, "Sources")).toBeHidden();
    await pane(page, "Files").click();
    await expect(row(page, "Sources")).toBeVisible();
    await run.getByRole("button", { name: "Review what it did" }).click();
    await expect(page.getByRole("button", { name: "Accept" })).toBeVisible();
  });
});

test("the user stops an agent that is thinking", async ({ page, vault }) => {
  const calls: [string, object][] = [["request_turn", { scope: ["**"], intent: "Think" }]];
  await withModel([{ text: "Hm.", calls }], async (url) => {
    await addModel(page, vault, url);
    await page.getByRole("textbox", { name: "What should Helper do?" }).fill("Think hard");
    await page.getByRole("button", { name: "Start" }).click();
    const run = page.getByRole("article", { name: "Think hard" });
    await expect(run.getByRole("status")).toHaveText("Working");
    await expect(run).toContainText("Hm.");
    await expect(page.getByRole("button", { name: /Show its changes/ })).toBeVisible();
    await page.getByRole("button", { name: "Stop" }).click();
    await expect(run.getByRole("status")).toHaveText("Stopped");
    await expect.poll(async () => (await vault.turns()).at(-1)?.state).toBe("abandoned");
  });
});

test("agents can be changed and removed", async ({ page, vault }) => {
  await open(page, vault, {});
  await addAgent(page, "Helper", "", () => Promise.resolve());
  await expect(page.getByText("Can't change anything")).toBeVisible();
  await expect(page.getByLabel("Key for api.anthropic.com")).toBeVisible();
  await page.getByRole("main").getByRole("button", { name: "Settings" }).click();
  await page.getByRole("textbox", { name: "Notes it can change" }).fill("../up/**");
  await page.getByRole("button", { name: "Save" }).click();
  await expect(page.getByRole("alert")).toContainText("scope");
  await page.getByRole("textbox", { name: "Notes it can change" }).fill("Notes/**");
  await page.getByRole("checkbox", { name: "Beginning each turn" }).check();
  await page.getByRole("button", { name: "Save" }).click();
  await expect(page.getByText("Can change Notes/**")).toBeVisible();
  const saved = JSON.parse(await read(vault.file(".nomoji/agents.json")));
  expect(saved[0].permissions).toMatchObject({ write: ["Notes/**"], approve: { turns: true } });

  await page.getByRole("main").getByRole("button", { name: "Settings" }).click();
  await page.getByRole("button", { name: "Remove…" }).click();
  await page.getByRole("button", { name: "Remove Helper" }).click();
  await expect(page.getByRole("button", { name: /^Helper/ })).toBeHidden();
  expect(JSON.parse(await read(vault.file(".nomoji/agents.json")))).toEqual([]);
});
