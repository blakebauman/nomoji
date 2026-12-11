import { expect, test } from "vitest";
import { FIT, frameHeight, type Size, within, zoomBy } from "./zoom";

const size: Size = { width: 400, height: 100, tallest: 300 };

test("what is under the pointer stays there", () => {
  const zoom = zoomBy(FIT, 2, 100, 50, size);
  expect(zoom).toEqual({ scale: 2, x: -100, y: 0 });
  // There is not room above for `y` to be more than 0, but `x` is as asked.
  expect((100 - zoom.x) / zoom.scale).toBe(100);
});

test("a diagram covers its frame, and is never smaller than it", () => {
  expect(zoomBy({ scale: 2, x: -100, y: 0 }, 0.1, 10, 10, size)).toEqual(FIT);
  expect(within({ scale: 2, x: -900, y: 50 }, size)).toEqual({ scale: 2, x: -400, y: 0 });
  expect(within({ scale: 4, x: 10, y: -900 }, size)).toEqual({ scale: 4, x: 0, y: -100 });
  expect(zoomBy(FIT, 1000, 0, 0, size).scale).toBe(8);
});

test("the frame grows until it is as tall as it may be", () => {
  expect(frameHeight(FIT, size)).toBe(100);
  expect(frameHeight({ ...FIT, scale: 2 }, size)).toBe(200);
  expect(frameHeight({ ...FIT, scale: 5 }, size)).toBe(300);
  // One that is already taller stays so.
  expect(frameHeight({ ...FIT, scale: 5 }, { ...size, height: 500 })).toBe(500);
});
