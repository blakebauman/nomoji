import { expect, test } from "vitest";
import { arrange, type Layout, makeSplit, panesIn, removePane, resize, splitPane } from "./layout";

const one: Layout<string> = { pane: "a" };
const two = splitPane(one, "a", "b", false);

test("splitting the same way again shares the pane's room", () => {
  const three = splitPane(two, "a", "c", false);
  expect(three).toMatchObject({ sizes: [0.25, 0.25, 0.5] });
  expect(panesIn(three)).toEqual(["a", "c", "b"]);
});

test("splitting the other way goes inside", () => {
  const { panes, dividers } = arrange(splitPane(two, "b", "c", true));
  expect(panes).toEqual([
    { pane: "a", rect: { left: 0, top: 0, width: 0.5, height: 1 } },
    { pane: "b", rect: { left: 0.5, top: 0, width: 0.5, height: 0.5 } },
    { pane: "c", rect: { left: 0.5, top: 0.5, width: 0.5, height: 0.5 } },
  ]);
  expect(dividers).toHaveLength(2);
});

test("removing a pane leaves no split of one, nor one in another that goes the same way", () => {
  expect(removePane(two, "b")).toEqual(one);
  expect(removePane(one, "a")).toBeNull();
  // a | (b / (c | d)), without b
  const nested = splitPane(splitPane(two, "b", "c", true), "c", "d", false);
  const flat = removePane(nested, "b");
  expect(flat).toEqual({
    vertical: false,
    children: [one, { pane: "c" }, { pane: "d" }],
    sizes: [0.5, 0.25, 0.25],
  });
});

test("dividers stop short of the edge", () => {
  if ("pane" in two) throw new Error("not split");
  const sizes = (by: number) =>
    arrange(resize(two, two, 0, by)).panes.map(({ rect }) => Math.round(rect.width * 100));
  expect(sizes(0.2)).toEqual([70, 30]);
  expect(sizes(-2)).toEqual([10, 90]);
});

test("sizes that make no sense are made to", () => {
  expect(makeSplit(true, [one, { pane: "b" }], [])).toMatchObject({ sizes: [0.5, 0.5] });
  expect(makeSplit(true, [null, one], [1, 1])).toEqual(one);
});
