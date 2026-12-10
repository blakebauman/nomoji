import { Layout } from "./layout";
import type { FromLayout, ToLayout } from "./messages";

/** How long to work before saying how it is going. */
const FRAME = 14;

let layout: Layout | null = null;
let version = 0;
let animate = true;
let timer: ReturnType<typeof setTimeout> | undefined;

function work() {
  timer = undefined;
  if (!layout) return;
  const end = performance.now() + FRAME;
  do layout.step();
  while (!layout.settled && performance.now() < end);
  if (animate || layout.settled) {
    const at = new Float32Array(layout.x.length * 2);
    for (let node = 0; node < layout.x.length; node++) {
      at[node * 2] = layout.x[node] ?? 0;
      at[node * 2 + 1] = layout.y[node] ?? 0;
    }
    const message: FromLayout = { version, at };
    postMessage(message, { transfer: [at.buffer] });
  }
  if (!layout.settled) timer = setTimeout(work);
}

addEventListener("message", ({ data }: MessageEvent<ToLayout>) => {
  if (data.kind === "start") {
    layout = new Layout(data.count, data.links, data.start);
    ({ version, animate } = data);
  } else if (data.kind === "hold") {
    layout?.hold(data.node, data.x, data.y);
    // Dragging is the user's own motion.
    animate = true;
  } else {
    layout?.letGo();
  }
  if (timer === undefined) timer = setTimeout(work);
});
