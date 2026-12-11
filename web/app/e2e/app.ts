import { type ChildProcess, spawn } from "node:child_process";
import { mkdir, mkdtemp, readdir, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { test as base, expect, type Page } from "@playwright/test";

/** What the Rust core sends back: see `apps/desktop/examples/e2e-bridge.rs`. */
type Message =
  | { id: number; ok: unknown }
  | { id: number; error: unknown }
  | { event: string; payload: unknown };

type Result = { ok: unknown } | { error: unknown };

/** The real Rust commands, running without a window. */
class Core {
  #next = 0;
  #waiting = new Map<number, (result: Result) => void>();
  #process: ChildProcess;
  onEvent: (event: string, payload: unknown) => void = () => {};

  constructor(vault: string, config: string) {
    this.#process = spawn(
      "cargo",
      ["run", "-q", "-p", "nomoji-desktop", "--example", "e2e-bridge"],
      {
        stdio: ["pipe", "pipe", "inherit"],
        env: { ...process.env, NOMOJI_E2E_VAULT: vault, NOMOJI_E2E_CONFIG: config },
      },
    );
    const { stdout } = this.#process;
    if (!stdout) throw new Error("the bridge has no output");
    createInterface({ input: stdout }).on("line", (line) => {
      const message = JSON.parse(line) as Message;
      if ("event" in message) {
        this.onEvent(message.event, message.payload);
      } else {
        this.#waiting.get(message.id)?.(message);
        this.#waiting.delete(message.id);
      }
    });
    this.#process.on("exit", () => {
      for (const resolve of this.#waiting.values()) resolve({ error: "the core stopped" });
    });
  }

  invoke(cmd: string, args: unknown): Promise<Result> {
    // The page can still be asking when a test ends.
    if (!this.#process.stdin?.writable) return Promise.resolve({ error: "the core stopped" });
    const id = this.#next++;
    return new Promise((resolve) => {
      this.#waiting.set(id, resolve);
      this.#process.stdin?.write(`${JSON.stringify({ id, cmd, args: args ?? {} })}\n`);
    });
  }

  async stop() {
    const stopped = new Promise((resolve) => this.#process.once("exit", resolve));
    this.#process.stdin?.end();
    await stopped;
  }
}

/** Holds the page to the app's security policy, except that it can talk to the test server. */
async function secure(page: Page) {
  const config = join(import.meta.dirname, "../../../apps/desktop/tauri.conf.json");
  const policy: string = JSON.parse(await readFile(config, "utf8")).app.security.csp;
  await page.route(/:1420\/$/, async (route) => {
    const response = await route.fetch();
    const headers = {
      ...response.headers(),
      "content-security-policy": policy.replace("connect-src", "connect-src 'self' ws:"),
    };
    await route.fulfill({ response, headers });
  });
  page.on("console", (message) => {
    const text = message.text();
    expect(text, "The security policy blocked something").not.toContain("Content Security Policy");
  });
}

/** Serves plugins' files. In the app, they come from `plugin:`. */
async function servePlugins(page: Page, core: Core) {
  await page.route(/:1420\/plugin\//, async (route) => {
    const path = new URL(route.request().url()).pathname.slice("/plugin".length);
    const result = await core.invoke("plugin-file", { path });
    if ("ok" in result && typeof result.ok === "string") {
      await route.fulfill({ body: result.ok, contentType: "text/javascript" });
    } else {
      await route.fulfill({ status: 404 });
    }
  });
}

/** Stands in for Tauri in the page, passing commands to `core`. */
async function connect(page: Page, core: Core) {
  await page.exposeFunction("__coreInvoke", (cmd: string, args: unknown) => core.invoke(cmd, args));
  await page.addInitScript(() => {
    const callbacks = new Map<number, (value: unknown) => void>();
    const listeners = new Map<number, { event: string; handler: number }>();
    let next = 1;
    const internals = {
      transformCallback(callback: (value: unknown) => void) {
        callbacks.set(next, callback);
        return next++;
      },
      unregisterCallback: (id: number) => callbacks.delete(id),
      async invoke(cmd: string, args: { event: string; handler: number; eventId: number }) {
        if (cmd === "plugin:event|listen") {
          listeners.set(args.handler, args);
          return args.handler;
        }
        if (cmd === "plugin:event|unlisten") return listeners.delete(args.eventId);
        if (cmd === "plugin:window|destroy") return Object.assign(window, { __closed: true });
        const invoke = Reflect.get(window, "__coreInvoke");
        const result: { ok: unknown } | { error: unknown } = await invoke(cmd, args);
        if ("error" in result) throw result.error;
        return result.ok;
      },
    };
    Object.assign(window, {
      __TAURI_INTERNALS__: {
        ...internals,
        metadata: { currentWindow: { label: "main" }, currentWebview: { label: "main" } },
      },
      __TAURI_EVENT_PLUGIN_INTERNALS__: {
        unregisterListener: (_event: string, id: number) => listeners.delete(id),
      },
      __coreEvent(event: string, payload: unknown) {
        for (const [id, listener] of listeners) {
          if (listener.event === event) callbacks.get(listener.handler)?.({ event, id, payload });
        }
      },
    });
  });
  core.onEvent = (event, payload) => {
    // The page may be navigating or closed, and then has no listeners to miss it.
    page
      .evaluate(([name, value]) => Reflect.get(window, "__coreEvent")?.(name, value), [
        event,
        payload,
      ] as const)
      .catch(() => {});
  };
}

export interface TurnRecord {
  actor: string;
  state: string;
  changes: { op: string; path: string; from?: string; diff: string | null }[];
}

/** What an agent does in a turn. Each write is of a whole note. */
export interface AgentScript {
  intent: string;
  memo: string;
  writes: ({ create: string; content: string } | { edit: string; content: string })[];
}

/** An empty vault folder. */
export class TestVault {
  constructor(readonly path: string) {}

  file(name: string) {
    return join(this.path, name);
  }

  /** Takes a turn as an agent called "researcher". The vault must not be open. */
  async agentTurn(script: AgentScript) {
    const agent = spawn("cargo", ["run", "-q", "-p", "nomoji-turn", "--example", "agent-turn"], {
      stdio: ["pipe", "inherit", "inherit"],
    });
    agent.stdin.end(JSON.stringify({ vault: this.path, ...script }));
    const code = await new Promise((resolve) => agent.once("exit", resolve));
    expect(code).toBe(0);
  }

  /** Every change record, oldest first. */
  async turns(): Promise<TurnRecord[]> {
    const dir = this.file(".nomoji/turns");
    const names = await readdir(dir, { recursive: true });
    const records = names.filter((name) => name.endsWith(".changes.json")).sort();
    return Promise.all(
      records.map(async (name) => JSON.parse(await readFile(join(dir, name), "utf8"))),
    );
  }
}

export const test = base.extend<{ vault: TestVault; config: string }>({
  /** The folder for what is remembered between runs of the app. */
  // biome-ignore lint/correctness/noEmptyPattern: Playwright requires a destructured argument.
  config: async ({}, use) => {
    const path = await mkdtemp(join(tmpdir(), "nomoji-config-"));
    await use(path);
    await rm(path, { recursive: true, force: true, maxRetries: 5 });
  },
  // biome-ignore lint/correctness/noEmptyPattern: Playwright requires a destructured argument.
  vault: async ({}, use) => {
    const path = await mkdtemp(join(tmpdir(), "nomoji-"));
    await use(new TestVault(path));
    await rm(path, { recursive: true, force: true, maxRetries: 5 });
  },
  // Depends on `vault` so that the core has stopped before the folder is removed.
  page: async ({ page, vault, config }, use) => {
    const core = new Core(vault.path, config);
    await connect(page, core);
    await secure(page);
    await servePlugins(page, core);
    await use(page);
    await core.stop();
  },
});

export { expect };

/** A row in the file list. */
export const row = (page: Page, name: string) => page.getByRole("treeitem", { name, exact: true });

/** It may be a preview. */
export const tab = (page: Page, name: string) =>
  page.getByRole("tab", {
    name: new RegExp(`^${name.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}(, preview)?$`),
  });

/** What closes a tab with a mouse. */
export const closer = (page: Page, name: string) =>
  page.locator(".tab", { has: tab(page, name) }).locator(".close");

/** Opens notes from the file list, each in a tab of its own. */
export async function openEach(page: Page, names: string[]) {
  for (const name of names) {
    await row(page, name).dblclick();
    await expect(tab(page, name)).toHaveAttribute("aria-selected", "true");
  }
}

/** Every open note's tab. */
export const tabs = (page: Page) =>
  page.getByRole("tablist", { name: "Open notes" }).getByRole("tab");

/** The panel of the active note. */
export const panel = (page: Page) => page.getByRole("main").getByRole("tabpanel");

/** The editor of the active note. */
export const editor = (page: Page) => page.getByRole("textbox", { name: "Note" });

/** Opens a vault holding `files`, by path and content. */
export async function open(page: Page, vault: TestVault, files: Record<string, string> = {}) {
  for (const [name, content] of Object.entries(files)) {
    await mkdir(vault.file(`${name}/..`), { recursive: true });
    await writeFile(vault.file(name), content);
  }
  await page.goto("/");
  await page.getByRole("button", { name: "Choose folder" }).click();
  await expect(page.getByRole("tree")).toBeVisible();
}
