import { expect, test } from "vitest";
import { Layout } from "./layout";

function settle(layout: Layout): number {
  let steps = 0;
  while (!layout.settled && steps < 2000) {
    layout.step();
    steps++;
  }
  return steps;
}

function distance({ x, y }: Layout, a: number, b: number): number {
  return Math.hypot((x[a] ?? 0) - (x[b] ?? 0), (y[a] ?? 0) - (y[b] ?? 0));
}

test("settles with what is linked together", () => {
  // Two groups of five.
  const links: number[] = [];
  for (const first of [0, 5]) {
    for (let a = first; a < first + 5; a++) {
      for (let b = a + 1; b < first + 5; b++) links.push(a, b);
    }
  }
  const layout = new Layout(10, Uint32Array.from(links));
  expect(settle(layout)).toBeLessThan(400);
  let widest = 0;
  let closest = Number.POSITIVE_INFINITY;
  for (let a = 0; a < 10; a++) {
    for (let b = a + 1; b < 10; b++) {
      const apart = distance(layout, a, b);
      expect(apart).toBeGreaterThan(1);
      if (a < 5 === b < 5) widest = Math.max(widest, apart);
      else closest = Math.min(closest, apart);
    }
  }
  expect(closest).toBeGreaterThan(widest / 2);
});

test("is the same each time, and stays when nothing has changed", () => {
  const links = Uint32Array.from([0, 1, 1, 2, 2, 3]);
  const [one, two] = [new Layout(4, links), new Layout(4, links)];
  settle(one);
  settle(two);
  expect([...one.x, ...one.y]).toEqual([...two.x, ...two.y]);
  const start = new Float32Array(8);
  for (let node = 0; node < 4; node++) start.set([one.x[node] ?? 0, one.y[node] ?? 0], node * 2);
  const again = new Layout(4, links, start);
  settle(again);
  for (let node = 0; node < 4; node++) {
    expect(Math.abs((again.x[node] ?? 0) - (one.x[node] ?? 0))).toBeLessThan(5);
  }
});

test("copes with nothing, one, and many in the same place", () => {
  for (const count of [0, 1, 50]) {
    const layout = new Layout(count, new Uint32Array(), new Float32Array(count * 2));
    settle(layout);
    expect([...layout.x, ...layout.y].every(Number.isFinite)).toBe(true);
  }
});

test("what is held stays where it is put", () => {
  const layout = new Layout(2, Uint32Array.from([0, 1]));
  layout.hold(0, 500, -500);
  for (let step = 0; step < 500; step++) layout.step();
  expect([layout.x[0], layout.y[0]]).toEqual([500, -500]);
  expect(layout.settled).toBe(false);
  layout.letGo();
  settle(layout);
  expect(layout.settled).toBe(true);
  expect(Math.abs(layout.x[0] ?? 0)).toBeLessThan(500);
});

test("pushes about as much as every pair would", () => {
  const count = 300;
  const start = new Float32Array(count * 2);
  for (let at = 0; at < start.length; at++) start[at] = ((at * 7919) % 1000) - 500;
  const layout = new Layout(count, new Uint32Array(), start);
  layout.step();
  // What the first step does, worked out again from all pairs.
  let [off, total] = [0, 0];
  const heat = 0.1 * 0.001 ** (1 / 300);
  for (let node = 0; node < count; node++) {
    const [x, y] = [start[node * 2] ?? 0, start[node * 2 + 1] ?? 0];
    let [pushX, pushY] = [-x * 0.05 * heat, -y * 0.05 * heat];
    for (let other = 0; other < count; other++) {
      if (other === node) continue;
      const right = x - (start[other * 2] ?? 0);
      const down = y - (start[other * 2 + 1] ?? 0);
      const push = (60 * heat) / Math.max(right * right + down * down, 1);
      pushX += right * push;
      pushY += down * push;
    }
    off += Math.hypot(
      (layout.x[node] ?? 0) - x - pushX * 0.6,
      (layout.y[node] ?? 0) - y - pushY * 0.6,
    );
    total += Math.hypot(pushX * 0.6, pushY * 0.6);
  }
  expect(off / total).toBeLessThan(0.1);
});
