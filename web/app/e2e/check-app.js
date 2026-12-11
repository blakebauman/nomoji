// The plugin that `check-app` puts in the vault. It notes what it finds in `Result.md`.
import { imported } from "./other.js";

const pause = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

/** Waits for something to be found, for a while. */
async function find(look) {
  for (let tries = 0; tries < 100; tries++) {
    const found = look();
    if (found) return found;
    await pause(100);
  }
  return null;
}

/** Whether a canvas has anything on it. It must have been drawn in this frame. */
function isDrawn(canvas) {
  const copy = document.createElement("canvas");
  copy.width = canvas.width;
  copy.height = canvas.height;
  const pen = copy.getContext("2d");
  pen.drawImage(canvas, 0, 0);
  const { data } = pen.getImageData(0, 0, copy.width, copy.height);
  return data.some((value, index) => index % 4 === 3 && value > 0);
}

/** Opens the graph, and finds whether it works. */
async function tryGraph() {
  const button = await find(() => document.querySelector('button[aria-label="Graph"]'));
  button?.click();
  const canvas = await find(() => document.querySelector('canvas[role="application"]'));
  if (!canvas) return { text: document.body.textContent };
  const press = (key) => canvas.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true }));
  const selected = new Set();
  // Notes can be told apart by the arrow keys only once they have places.
  const keys = ["ArrowUp", "ArrowRight", "ArrowDown", "ArrowLeft"];
  const arranged = await find(() => {
    const name = document.querySelector('[data-testid="graph-said"]')?.textContent;
    if (name) selected.add(name);
    press(keys[0]);
    keys.push(keys.shift());
    return selected.size > 1;
  });
  const drawn = await find(() => {
    let drawn = false;
    press("0");
    requestAnimationFrame(() => {
      drawn = isDrawn(canvas);
      if (drawn) canvas.dataset.drawn = "true";
    });
    return canvas.dataset.drawn;
  });
  const text = canvas.closest("section")?.textContent;
  return { arranged: arranged === true, drawn: drawn === "true", selected: [...selected], text };
}

/** Opens the note with a diagram, and finds whether it is drawn. */
async function tryDiagram() {
  const notes = () => [...document.querySelectorAll('[role="treeitem"]')];
  const note = await find(() => notes().find((item) => item.textContent.trim() === "diagram"));
  note?.click();
  const picture = await find(() => {
    const drawn = document.querySelector(".cm-diagram")?.shadowRoot?.querySelector("svg");
    return drawn?.textContent.includes("Second") && drawn.getBoundingClientRect().height > 20;
  });
  const problem = document.querySelector(".cm-diagram-problem")?.textContent;
  return { diagram: picture === true, diagramProblem: problem ?? null };
}

export default {
  async start(api) {
    const blocked = [];
    document.addEventListener("securitypolicyviolation", ({ effectiveDirective, blockedURI }) => {
      blocked.push(`${effectiveDirective} ${blockedURI}`);
    });
    // It fails in any case, as nothing is there. What matters is whether the policy stopped it.
    await fetch("http://127.0.0.1:9/").catch(() => {});
    const popupBlocked = !window.open("http://127.0.0.1:9/popup");
    location.href = "http://127.0.0.1:9/away";
    await pause(1000);
    const at = location.href;
    // Windows says so only a while after the request fails.
    const fetchBlocked = blocked.some((what) => what.startsWith("connect-src"));
    const result = { imported, fetchBlocked, popupBlocked, stayed: true, at, blocked };
    // Starting must not wait for the app, which may be waiting for this.
    const tryAll = async () => ({ ...(await tryDiagram()), ...(await tryGraph()) });
    tryAll().then((found) =>
      api.notes.change({ scope: ["Result.md"], intent: "Check the app" }, (turn) =>
        turn.create("Result.md", JSON.stringify({ ...result, ...found })),
      ),
    );
  },
};
