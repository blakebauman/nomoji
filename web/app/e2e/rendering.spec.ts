import { writeFile } from "node:fs/promises";
import type { Page } from "@playwright/test";
import { editor, expect, open, row, tab, test } from "./app";

const PIXEL =
  "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

test("tables, math, callouts and code are drawn", async ({ page, vault }) => {
  const doc = `Top

| Name | Amount |
| ---- | -----: |
| *One* [[Other\\|link]] | \`a\\|b\` |
| | <b>2</b> |

$$
\\frac{1}{2}
$$

> [!warning] Careful
> Some **text**

Inline $x^2$ here.

\`\`\`js
const answer = "text";
\`\`\`
`;
  await open(page, vault, { "A.md": doc, "Other.md": "x" });
  await row(page, "A").click();
  const table = editor(page).getByRole("table");
  await expect(table.getByRole("columnheader")).toHaveText(["Name", "Amount"]);
  // HTML stays as text.
  await expect(table.getByRole("cell")).toHaveText(["One link", "a|b", "", "<b>2</b>"]);
  await expect(table.getByRole("cell").nth(1)).toHaveCSS("text-align", "right");
  await expect(editor(page).locator(".cm-math .katex")).toBeVisible();
  await expect(editor(page).locator(".cm-math-inline .katex")).toBeVisible();
  await expect(editor(page).getByText("Careful")).toHaveCSS("font-weight", "650");
  await expect(editor(page).getByText("[!warning]")).toBeHidden();
  const keyword = editor(page).getByText("const", { exact: true });
  const ink = await editor(page).evaluate((element) => getComputedStyle(element).color);
  await expect(keyword).not.toHaveCSS("color", ink);

  // Clicking a cell puts the cursor in its source.
  await table.getByRole("cell").nth(3).click();
  await expect(table).toBeHidden();
  await page.keyboard.type("new ");
  await expect(editor(page)).toContainText("| | new <b>2</b> |");
  await editor(page).getByText("Top").click();
  await expect(table.getByRole("cell").last()).toHaveText("new <b>2</b>");

  await table.getByText("link").click();
  await expect(tab(page, "Other")).toHaveAttribute("aria-selected", "true");
});

test("arrow keys go through what is drawn", async ({ page, vault }) => {
  await open(page, vault, { "A.md": "Top\n\n| a |\n| - |\n| 1 |\n\nBottom" });
  await row(page, "A").click();
  await editor(page).getByText("Top").click();
  await expect(editor(page).getByRole("table")).toBeVisible();
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("ArrowDown");
  await expect(editor(page).getByRole("table")).toBeHidden();
  await page.keyboard.press("End");
  for (let letter = 0; letter < 2; letter++) await page.keyboard.press("ArrowLeft");
  await page.keyboard.type("x");
  await expect(editor(page)).toContainText("| ax |");
  for (let line = 0; line < 4; line++) await page.keyboard.press("ArrowDown");
  await expect(editor(page).getByRole("table")).toBeVisible();
  await page.keyboard.press("ArrowUp");
  await page.keyboard.press("ArrowUp");
  await expect(editor(page).getByRole("table")).toBeHidden();
  await page.keyboard.press("End");
  for (let letter = 0; letter < 2; letter++) await page.keyboard.press("ArrowLeft");
  await page.keyboard.type("y");
  await expect(editor(page)).toContainText("| 1y |");
});

test("embeds show notes and images, and keep up with them", async ({ page, vault }) => {
  await open(page, vault, {
    "A.md": "Top\n\n![[Folder/B#Part]]\n\n![[pixel.png|40]]\n\n![[Gone]]\n\n![[A]]\n",
    "Folder/B.md": "# B\nnot this\n## Part\nsome *text*, [[C]]\n## Next\nnor this",
    "Folder/C.md": "x",
  });
  await writeFile(vault.file("pixel.png"), Buffer.from(PIXEL, "base64"));
  await row(page, "A").click();
  const embed = editor(page).locator(".cm-embed").first();
  await expect(embed).toContainText("B, Part");
  await expect(embed).toContainText("some text, C");
  await expect(embed).not.toContainText("this");
  // The note is also shown in itself.
  const image = editor(page).getByRole("img", { name: "pixel.png" }).first();
  await expect(image).toHaveJSProperty("naturalWidth", 1);
  await expect(image).toHaveCSS("width", "40px");
  await expect(editor(page).getByText("Gone (not found)").first()).toBeVisible();
  // One in itself ends.
  await expect(editor(page).getByText("![[A]]").first()).toBeVisible();

  await writeFile(vault.file("Folder/B.md"), "## Part\nchanged");
  await expect(embed).toContainText("changed");
  await writeFile(vault.file("Gone.md"), "here now");
  await expect(editor(page).getByText("here now").first()).toBeVisible();
  await writeFile(vault.file("Folder/B.md"), "## Part\n[[C]]");
  await embed.getByText("C", { exact: true }).click();
  await expect(tab(page, "C")).toHaveAttribute("aria-selected", "true");
});

/** The median time from pressing a key to the frame that shows it, in milliseconds. */
async function typingTime(page: Page): Promise<number> {
  await editor(page).getByText("Top").click();
  await page.evaluate(() => {
    const times: number[] = [];
    Object.assign(window, { __times: times });
    const measure = () => {
      const start = performance.now();
      requestAnimationFrame(() => setTimeout(() => times.push(performance.now() - start)));
    };
    Reflect.get(window, "__stop")?.();
    addEventListener("keydown", measure, true);
    Object.assign(window, { __stop: () => removeEventListener("keydown", measure, true) });
  });
  for (let count = 0; count < 40; count++) await page.keyboard.press("x");
  const times = await page.evaluate(() => Reflect.get(window, "__times") as number[]);
  return times.sort((a, b) => a - b)[Math.floor(times.length / 2)] ?? Number.POSITIVE_INFINITY;
}

test("typing in a long note is as quick as in a short one", async ({ page, vault }) => {
  const part =
    "# Heading\n\nSome *text* with $x$ and [[B]].\n\n| a | b |\n| - | - |\n| 1 | 2 |\n\n";
  await open(page, vault, {
    "Long.md": `Top\n\n${part.repeat(1500)}`,
    "Short.md": `Top\n\n${part}`,
    "B.md": "",
  });
  await row(page, "Short").click();
  await expect(tab(page, "Short")).toHaveAttribute("aria-selected", "true");
  const short = await typingTime(page);
  await row(page, "Long").click();
  await expect(tab(page, "Long")).toHaveAttribute("aria-selected", "true");
  const long = await typingTime(page);
  console.log(`keystroke to frame: ${short.toFixed(1)} ms, in a long note ${long.toFixed(1)} ms`);
  // Computers differ, so there is no one limit. This has room for a frame or two of chance.
  expect(long).toBeLessThan(short * 1.5 + 20);
});
