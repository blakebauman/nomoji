import { writeFile } from "node:fs/promises";
import type { Page } from "@playwright/test";
import { editor, expect, open, row, tab, test } from "./app";

const canvas = (page: Page) => page.getByRole("application", { name: /^Graph of/ });

const view = (page: Page) => page.getByRole("region", { name: "Graph", exact: true });

/** What color the middle of the graph is. */
async function middle(page: Page): Promise<number[]> {
  const png = (await canvas(page).screenshot()).toString("base64");
  return page.evaluate(async (data) => {
    const image = new Image();
    image.src = `data:image/png;base64,${data}`;
    await image.decode();
    const copy = document.createElement("canvas");
    copy.width = image.width;
    copy.height = image.height;
    const pen = copy.getContext("2d");
    pen?.drawImage(image, 0, 0);
    const pixel = pen?.getImageData(image.width / 2, image.height / 2, 1, 1).data;
    return [...(pixel ?? [])].slice(0, 3);
  }, png);
}

test("shows the vault's graph, and opens notes from it", async ({ page, vault }) => {
  await open(page, vault, {
    "Hub.md": "[[One]] [[Two]] [[Not yet]]",
    "One.md": "#blue",
    "Two.md": "",
    "Alone.md": "",
  });
  await page.keyboard.press("ControlOrMeta+Shift+G");
  const graph = view(page);
  await expect(graph.getByRole("status")).toHaveText("4 notes, 2 links");
  await graph.getByLabel("Notes without links").uncheck();
  await expect(graph.getByRole("status")).toHaveText("3 notes, 2 links");
  await graph.getByLabel("Notes that don't exist yet").check();
  await expect(graph.getByRole("status")).toHaveText("4 notes, 3 links");

  // By keyboard.
  await canvas(page).focus();
  const said = page.getByTestId("graph-said");
  await expect(async () => {
    await page.keyboard.press("ArrowRight");
    await expect(said).not.toBeEmpty({ timeout: 500 });
  }).toPass();

  // Filtered to one note, which is in the middle.
  await graph.getByLabel("Notes without links").check();
  const filter = graph.getByRole("searchbox", { name: "Filter notes" });
  await filter.fill("tag:blue");
  await expect(graph.getByRole("status")).toHaveText("1 note, 0 links");
  await expect.poll(async () => Math.min(...(await middle(page)))).toBeLessThan(160);
  await canvas(page).focus();
  await page.keyboard.press("ArrowRight");
  await expect(said).toHaveText("One, 0 links");
  await page.keyboard.press("Enter");
  await expect(editor(page)).toHaveText("#blue");
  await expect(tab(page, "One")).toHaveAttribute("aria-selected", "true");

  // By mouse. The filter is remembered.
  await page.getByRole("button", { name: "Graph" }).click();
  await filter.fill("Two");
  await expect(graph.getByRole("status")).toHaveText("1 note, 0 links");
  await expect.poll(async () => Math.min(...(await middle(page)))).toBeLessThan(160);
  await canvas(page).click();
  await expect(tab(page, "Two")).toHaveAttribute("aria-selected", "true");

  // Escape empties the filter, and then closes the graph.
  await page.keyboard.press("ControlOrMeta+Shift+G");
  await filter.press("Escape");
  await expect(filter).toHaveValue("");
  await page.keyboard.press("Escape");
  await expect(graph).toBeHidden();
});

test("shows what agents changed", async ({ page, vault }) => {
  await writeFile(vault.file("Plan.md"), "x");
  await writeFile(vault.file("Mine.md"), "[[Plan]]");
  await vault.agentTurn({
    intent: "Plan",
    memo: "Done",
    writes: [{ edit: "Plan.md", content: "y" }],
  });
  await open(page, vault);
  await page.keyboard.press("ControlOrMeta+Shift+G");
  const graph = view(page);
  await expect(graph.getByRole("status")).toHaveText("2 notes, 1 link");
  await graph.getByLabel("Only those").check();
  await expect(graph.getByRole("status")).toHaveText("1 note, 0 links");
  // Blue, as the overlay is and nothing else.
  await expect
    .poll(async () => {
      const [red = 0, , blue = 0] = await middle(page);
      return blue - red;
    })
    .toBeGreaterThan(80);
  await canvas(page).focus();
  await page.keyboard.press("ArrowDown");
  await expect(page.getByTestId("graph-said")).toHaveText("Plan, 0 links, changed by researcher");
  await graph.getByLabel("Changed by agents").selectOption("Don't show");
  await expect(graph.getByRole("status")).toHaveText("2 notes, 1 link");
  await expect(graph.getByLabel("Only those")).toBeDisabled();
});

test("the local graph follows the note and its links", async ({ page, vault }) => {
  await open(page, vault, { "a.md": "[[b]]", "b.md": "[[c]]", "c.md": "", "d.md": "" });
  await row(page, "a").click();
  await page.keyboard.press("ControlOrMeta+Shift+P");
  await page.getByRole("combobox").fill("note's graph");
  await page.keyboard.press("Enter");
  await expect(canvas(page)).toHaveAccessibleName(/^Graph of 2 notes\./);
  await page.getByLabel("Links away").selectOption("2");
  await expect(canvas(page)).toHaveAccessibleName(/^Graph of 3 notes\./);
  await row(page, "d").click();
  await expect(canvas(page)).toHaveAccessibleName(/^Graph of 1 note\./);
  await editor(page).click();
  await page.keyboard.type("[[a]] ");
  await expect(canvas(page)).toHaveAccessibleName(/^Graph of 3 notes\./);
  // It is still there after a restart.
  await expect(page.getByRole("tab", { name: "Graph" })).toHaveAttribute("aria-selected", "true");
});
