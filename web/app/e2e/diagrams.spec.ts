import { editor, expect, open, row, test } from "./app";

const FENCE = "```";

function note(source: string) {
  return `Top\n\n${FENCE}mermaid\n${source}\n${FENCE}\n\nBottom\n`;
}

test("Mermaid diagrams are drawn, and their source shows when clicked", async ({ page, vault }) => {
  await open(page, vault, { "A.md": note("flowchart LR\n  a[First] --> b[Second]") });
  await row(page, "A").click();
  const diagram = editor(page).locator(".cm-diagram svg");
  await expect(diagram).toBeVisible();
  await expect(diagram).toContainText("Second");
  const box = await diagram.boundingBox();
  expect(box?.height).toBeGreaterThan(40);

  // Text below is where the editor thinks it is.
  await editor(page).getByText("Bottom").click();
  await page.keyboard.press("End");
  await page.keyboard.type(" line");
  await expect(editor(page)).toContainText("Bottom line");

  await diagram.click();
  await expect(diagram).toBeHidden();
  await expect(editor(page)).toContainText("flowchart LR");
  await editor(page).getByText("Top").click();
  await expect(diagram).toBeVisible();
});

test("a diagram that can't be drawn says why, and others still are", async ({ page, vault }) => {
  const good = note("sequenceDiagram\n  A->>B: hello");
  await open(page, vault, { "A.md": note("flowchart LR\n  a --") + good });
  await row(page, "A").click();
  await expect(editor(page).getByRole("alert")).toContainText(
    /Couldn't draw this diagram.*error/is,
  );
  await expect(editor(page).locator(".cm-diagram svg")).toContainText("hello");
  // Mermaid leaves nothing behind.
  await expect(page.locator("body > [id^=ddiagram]")).toHaveCount(0);
});

test("diagrams follow the theme", async ({ page, vault }) => {
  await page.emulateMedia({ colorScheme: "light" });
  await open(page, vault, { "A.md": note("flowchart LR\n  a[First] --> b[Second]") });
  await row(page, "A").click();
  const box = editor(page).locator(".cm-diagram svg .node rect").first();
  await expect(box).toBeVisible();
  const fill = () => box.evaluate((element) => getComputedStyle(element).fill);
  const light = await fill();
  await page.emulateMedia({ colorScheme: "dark" });
  await expect.poll(fill).not.toBe(light);
  const dark = await fill();
  await page.evaluate(() => {
    document.documentElement.dataset.theme = "ulysses";
    document.documentElement.style.colorScheme = "light";
  });
  await expect.poll(fill).toBe("rgb(234, 234, 234)");
  expect(dark).not.toBe(light);

  // As a snippet does.
  await page.evaluate(() => {
    const style = document.createElement("style");
    style.id = "snippet";
    style.textContent = ":root[data-theme] { --panel: rgb(1, 2, 3); }";
    document.head.append(style);
  });
  await expect.poll(fill).toBe("rgb(1, 2, 3)");
  await page.evaluate(() => document.querySelector("#snippet")?.remove());
  await expect.poll(fill).toBe("rgb(234, 234, 234)");
});

test("a diagram can't change the app or lead out of it", async ({ page, vault }) => {
  const source = `%%{init: {"securityLevel": "loose", "themeCSS": "& { position: fixed; } body, .x { outline: 7px solid red; }"}}%%
flowchart LR
  a["<img src=x onerror='window.__bad = 1'>First"] --> b[Second]
  click a href "http://127.0.0.1:9/away"
  click b href "javascript:window.__bad = 1"`;
  await open(page, vault, { "A.md": note(source) });
  await row(page, "A").click();
  const diagram = editor(page).locator(".cm-diagram svg");
  await expect(diagram).toBeVisible();
  await expect(diagram).not.toHaveCSS("position", "fixed");
  await expect(page.locator("body")).not.toHaveCSS("outline-width", "7px");
  const link = diagram.locator("a").first();
  await expect(link).toBeAttached();
  for (const name of ["href", "xlink:href"]) {
    expect(await link.evaluate((element, name) => element.getAttribute(name), name)).toBeNull();
  }
  const at = page.url();
  await diagram.getByText("First").click();
  expect(page.url()).toBe(at);
  expect(await page.evaluate(() => Reflect.get(window, "__bad"))).toBeUndefined();
});
