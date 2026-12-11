<script lang="ts">
  import type { TouchInfo } from "@nomoji/ipc";
  import { untrack } from "svelte";
  import { actorName } from "../turn-timeline/turn";
  import type { FromLayout, ToLayout } from "./messages";
  import { type GraphNode, nextNode, type Shown } from "./model";
  import { type Color, readColor } from "../../workspace/colors";
  import { type Camera, Renderer, RING } from "./renderer";

  const {
    shown,
    touched,
    active,
    places,
    theme,
    onopen,
  }: {
    shown: Shown;
    /** What agents changed, by path. */
    touched: ReadonlyMap<string, TouchInfo>;
    /** The path of the active note. */
    active: string | null;
    /** Where notes were, by key. This keeps it up to date. */
    places: Map<string, readonly [number, number]>;
    /** Changes when the colors may have. */
    theme: unknown;
    onopen: (path: string) => void;
  } = $props();

  let area: HTMLElement;
  let canvas: HTMLCanvasElement;
  let names: HTMLCanvasElement;
  let problem = $state<string | null>(null);
  /** The place in `shown.nodes` of the one that the keyboard is on. */
  let selected = $state<number | null>(null);
  let hovered = $state<number | null>(null);
  let said = $state("");
  /** Goes up when the colors may have changed. */
  let colors = $state(0);

  let renderer: Renderer | null = null;
  let worker: Worker | null = null;
  let version = 0;
  let at: Float32Array = new Float32Array();
  let camera: Camera = { x: 0, y: 0, zoom: 1 };
  /** Whether the user has moved the camera, so that it stays. */
  let moved = false;
  let frame = 0;
  let placed = false;

  const MIN_ZOOM = 0.02;
  const MAX_ZOOM = 8;
  /** As close as showing everything goes. */
  const FIT_ZOOM = 2;
  const MAX_NAMES = 60;
  /** How far a press may move and still be a click, in pixels. */
  const SLOP = 4;

  const radiusOf = ({ degree }: GraphNode) => 3 + Math.sqrt(degree) * 1.2;
  /** How far it reaches on the screen. */
  function reachOf(each: GraphNode): number {
    const ring = each.path !== null && touched.has(each.path) ? RING : 1;
    return Math.max(radiusOf(each) * camera.zoom, 2) * ring;
  }

  const focus = $derived(hovered ?? selected);

  /** Draws before the next frame. */
  function redraw() {
    frame ||= requestAnimationFrame(() => {
      frame = 0;
      if (!renderer || !placed) return;
      if (!moved) fit();
      renderer.draw(camera);
      drawNames();
    });
  }

  function fit() {
    const { clientWidth: width, clientHeight: height } = area;
    let [left, top, right, bottom] = [Infinity, Infinity, -Infinity, -Infinity];
    for (let node = 0; node < at.length; node += 2) {
      left = Math.min(left, at[node] ?? 0);
      right = Math.max(right, at[node] ?? 0);
      top = Math.min(top, at[node + 1] ?? 0);
      bottom = Math.max(bottom, at[node + 1] ?? 0);
    }
    if (left > right) return;
    const zoom = Math.max(
      MIN_ZOOM,
      Math.min(FIT_ZOOM, (width - 48) / (right - left + 20), (height - 48) / (bottom - top + 20)),
    );
    camera = {
      zoom,
      x: width / 2 - ((left + right) / 2) * zoom,
      y: height / 2 - ((top + bottom) / 2) * zoom,
    };
  }

  function screenOf(node: number): [number, number] {
    const x = (at[node * 2] ?? 0) * camera.zoom + camera.x;
    const y = (at[node * 2 + 1] ?? 0) * camera.zoom + camera.y;
    return [x, y];
  }

  /** The node at a place in the canvas. */
  function nodeAt(x: number, y: number): number | null {
    let best: number | null = null;
    let least = Infinity;
    for (const [node, each] of shown.nodes.entries()) {
      const [left, top] = screenOf(node);
      const distance = Math.hypot(left - x, top - y);
      const reach = Math.max(radiusOf(each) * camera.zoom + 3, 8);
      if (distance < reach && distance < least) {
        least = distance;
        best = node;
      }
    }
    return best;
  }

  function linkedTo(node: number): Set<number> {
    const found = new Set<number>();
    const { links } = shown;
    for (let link = 0; link < links.length; link += 2) {
      if (links[link] === node) found.add(links[link + 1] ?? 0);
      if (links[link + 1] === node) found.add(links[link] ?? 0);
    }
    return found;
  }

  /** The nodes to name, most important first. */
  function toName(): number[] {
    const { nodes } = shown;
    const first = new Set<number>();
    if (focus !== null) {
      first.add(focus);
      for (const node of linkedTo(focus)) first.add(node);
      return [...first].slice(0, MAX_NAMES);
    }
    const { clientWidth, clientHeight } = area;
    const visible = [...nodes.keys()].filter((node) => {
      const [x, y] = screenOf(node);
      return x > 0 && y > 0 && x < clientWidth && y < clientHeight;
    });
    const weight = (node: number) => {
      const each = nodes[node];
      return each?.path !== null && each?.path === active ? Infinity : (each?.degree ?? 0);
    };
    return visible.sort((a, b) => weight(b) - weight(a)).slice(0, MAX_NAMES);
  }

  function drawNames() {
    const pen = names.getContext("2d");
    if (!pen) return;
    const ratio = devicePixelRatio;
    const { clientWidth: width, clientHeight: height } = area;
    names.width = Math.round(width * ratio);
    names.height = Math.round(height * ratio);
    pen.scale(ratio, ratio);
    const style = getComputedStyle(area);
    pen.font = `12px ${style.fontFamily}`;
    pen.textAlign = "center";
    pen.textBaseline = "top";
    pen.fillStyle = style.color;
    pen.strokeStyle = style.backgroundColor;
    pen.lineWidth = 3;
    pen.lineJoin = "round";
    /** Where there already are names. */
    const taken: [number, number, number, number][] = [];
    for (const node of toName()) {
      const each = shown.nodes[node];
      if (!each) continue;
      const name = each.name.length > 40 ? `${each.name.slice(0, 39)}…` : each.name;
      const [x, middle] = screenOf(node);
      const y = middle + reachOf(each) + 4;
      const half = pen.measureText(name).width / 2 + 2;
      const box: [number, number, number, number] = [x - half, y, x + half, y + 15];
      const overlaps = taken.some(
        ([left, top, right, bottom]) =>
          box[0] < right && box[2] > left && box[1] < bottom && box[3] > top,
      );
      if (overlaps && node !== focus) continue;
      taken.push(box);
      pen.strokeText(name, x, y);
      pen.fillText(name, x, y);
    }
    if (selected !== null && document.activeElement === canvas) {
      const each = shown.nodes[selected];
      const [x, y] = screenOf(selected);
      pen.beginPath();
      pen.arc(x, y, (each ? reachOf(each) : 2) + 5, 0, Math.PI * 2);
      pen.lineWidth = 2;
      pen.strokeStyle = style.color;
      pen.stroke();
    }
  }

  function look() {
    if (!renderer) return;
    const { nodes, links } = shown;
    const [plain, accent, agent, line] = ["--muted", "--accent", "--agent-mark", "--muted"].map(
      (name): Color => readColor(area, name),
    ) as [Color, Color, Color, Color];
    const near = focus === null ? null : linkedTo(focus);
    const looks = nodes.map((each, node) => {
      const isTouched = each.path !== null && touched.has(each.path);
      const isActive = each.path !== null && each.path === active;
      const faded = near !== null && node !== focus && !near.has(node);
      return {
        radius: radiusOf(each),
        color: isActive ? accent : isTouched ? agent : plain,
        ring: isTouched,
        opacity: (faded ? 0.25 : 1) * (each.path === null ? 0.45 : 1),
      };
    });
    const many = links.length > 20_000;
    renderer.setLooks(looks, links, (from, to) => {
      if (focus === null) return { color: line, opacity: many ? 0.12 : 0.4 };
      return from === focus || to === focus
        ? { color: accent, opacity: 1 }
        : { color: line, opacity: many ? 0.05 : 0.15 };
    });
    if (at.length === nodes.length * 2) renderer.setPlaces(at);
    redraw();
  }

  function tell(message: ToLayout) {
    worker?.postMessage(message);
  }

  $effect(() => {
    try {
      renderer = new Renderer(canvas);
    } catch (error) {
      problem = error instanceof Error ? error.message : String(error);
      return;
    }
    // Without this, it wouldn't come back.
    const lost = (event: Event) => event.preventDefault();
    const restored = () => {
      renderer?.restore();
      look();
    };
    canvas.addEventListener("webglcontextlost", lost);
    canvas.addEventListener("webglcontextrestored", restored);
    const layout = new Worker(new URL("./layout.worker.ts", import.meta.url), { type: "module" });
    worker = layout;
    layout.onmessage = ({ data }: MessageEvent<FromLayout>) => {
      if (data.version !== version) return;
      at = data.at;
      placed = true;
      for (const [node, { key }] of shown.nodes.entries()) {
        places.set(key, [at[node * 2] ?? 0, at[node * 2 + 1] ?? 0]);
      }
      renderer?.setPlaces(at);
      redraw();
    };
    layout.onerror = (event) => {
      problem = event.message || "The layout couldn't start.";
    };
    const resized = new ResizeObserver(redraw);
    resized.observe(area);
    const dark = matchMedia("(prefers-color-scheme: dark)");
    const recolor = () => colors++;
    dark.addEventListener("change", recolor);
    const theme = new MutationObserver(recolor);
    theme.observe(document.documentElement, { attributeFilter: ["data-theme"] });
    return () => {
      canvas.removeEventListener("webglcontextlost", lost);
      canvas.removeEventListener("webglcontextrestored", restored);
      dark.removeEventListener("change", recolor);
      theme.disconnect();
      resized.disconnect();
      layout.terminate();
      worker = null;
      renderer?.destroy();
      renderer = null;
      cancelAnimationFrame(frame);
      frame = 0;
    };
  });

  // What is linked has changed.
  $effect(() => {
    const { nodes, links } = shown;
    untrack(() => {
      placed = false;
      selected = null;
      hovered = null;
      said = "";
      const start = new Float32Array(nodes.length * 2).fill(Number.NaN);
      for (const [node, { key }] of nodes.entries()) {
        const place = places.get(key);
        if (place) start.set(place, node * 2);
      }
      tell({
        kind: "start",
        version: ++version,
        count: nodes.length,
        links,
        start,
        animate: !matchMedia("(prefers-reduced-motion: reduce)").matches,
      });
    });
  });

  $effect(() => {
    void theme;
    void colors;
    look();
  });

  function zoomBy(by: number, x = area.clientWidth / 2, y = area.clientHeight / 2) {
    const zoom = Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, camera.zoom * by));
    const change = zoom / camera.zoom;
    camera = { zoom, x: x - (x - camera.x) * change, y: y - (y - camera.y) * change };
    moved = true;
    redraw();
  }

  // Svelte's own listener couldn't keep the page from scrolling.
  function wheel(element: HTMLElement) {
    const listener = (event: WheelEvent) => {
      event.preventDefault();
      const box = element.getBoundingClientRect();
      zoomBy(Math.exp(-event.deltaY / 400), event.clientX - box.left, event.clientY - box.top);
    };
    element.addEventListener("wheel", listener, { passive: false });
    return { destroy: () => element.removeEventListener("wheel", listener) };
  }

  interface Press {
    node: number | null;
    x: number;
    y: number;
    dragging: boolean;
  }
  let press: Press | null = null;

  function pointIn(event: PointerEvent): [number, number] {
    const box = canvas.getBoundingClientRect();
    return [event.clientX - box.left, event.clientY - box.top];
  }

  function down(event: PointerEvent) {
    if (event.button !== 0) return;
    const [x, y] = pointIn(event);
    press = { node: nodeAt(x, y), x, y, dragging: false };
    canvas.setPointerCapture(event.pointerId);
  }

  function move(event: PointerEvent) {
    const [x, y] = pointIn(event);
    if (!press) {
      hovered = nodeAt(x, y);
      return;
    }
    if (!press.dragging && Math.hypot(x - press.x, y - press.y) < SLOP) return;
    press.dragging = true;
    moved = true;
    if (press.node === null) {
      camera = { ...camera, x: camera.x + x - press.x, y: camera.y + y - press.y };
      press.x = x;
      press.y = y;
      redraw();
    } else {
      const { zoom } = camera;
      tell({ kind: "hold", node: press.node, x: (x - camera.x) / zoom, y: (y - camera.y) / zoom });
    }
  }

  function up() {
    const was = press;
    press = null;
    if (!was || was.node === null) return;
    if (was.dragging) tell({ kind: "letGo" });
    else open(was.node);
  }

  function cancel() {
    if (press?.dragging && press.node !== null) tell({ kind: "letGo" });
    press = null;
  }

  function open(node: number) {
    const path = shown.nodes[node]?.path;
    if (path) onopen(path);
  }

  function describe(node: number): string {
    const each = shown.nodes[node];
    if (!each) return "";
    const links = `${each.degree} ${each.degree === 1 ? "link" : "links"}`;
    const touch = each.path === null ? undefined : touched.get(each.path);
    const parts = [each.name, links];
    if (each.path === null) parts.push("doesn't exist yet");
    if (touch) parts.push(`changed by ${actorName(touch.actor)}`);
    return parts.join(", ");
  }

  function select(node: number) {
    selected = node;
    hovered = null;
    said = describe(node);
    const [x, y] = screenOf(node);
    const { clientWidth: width, clientHeight: height } = area;
    if (x < 0 || y < 0 || x > width || y > height) {
      camera = { ...camera, x: camera.x + width / 2 - x, y: camera.y + height / 2 - y };
      moved = true;
    }
    redraw();
  }

  /** Where the keyboard begins: the active note, or the one with the most links. */
  function firstNode(): number | null {
    const { nodes } = shown;
    const found = nodes.findIndex(({ path }) => path !== null && path === active);
    if (found >= 0) return found;
    let best: number | null = null;
    for (const [node, { degree }] of nodes.entries()) {
      if (best === null || degree > (nodes[best]?.degree ?? 0)) best = node;
    }
    return best;
  }

  const ARROWS: Record<string, readonly [number, number]> = {
    ArrowRight: [1, 0],
    ArrowLeft: [-1, 0],
    ArrowDown: [0, 1],
    ArrowUp: [0, -1],
  };

  function keydown(event: KeyboardEvent) {
    if (event.metaKey || event.ctrlKey || event.altKey) return;
    const arrow = ARROWS[event.key];
    if (arrow) {
      const next = selected === null ? firstNode() : nextNode(at, selected, ...arrow);
      if (next !== null) select(next);
    } else if (event.key === "Enter" && selected !== null) open(selected);
    else if (event.key === "+" || event.key === "=") zoomBy(1.25);
    else if (event.key === "-") zoomBy(0.8);
    else if (event.key === "0") {
      moved = false;
      redraw();
    } else return;
    event.preventDefault();
  }
</script>

<div class="area" bind:this={area}>
  {#if problem}
    <p>The graph can't be drawn: {problem}</p>
  {/if}
  <!-- svelte-ignore a11y_no_interactive_element_to_noninteractive_role, a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
  <canvas
    bind:this={canvas}
    hidden={problem !== null}
    class:pointing={hovered !== null && shown.nodes[hovered]?.path !== null}
    tabindex="0"
    role="application"
    aria-label="Graph of {shown.nodes.length} {shown.nodes.length === 1 ? "note" : "notes"}. Use the arrow keys to go from one to another, and Enter to open it."
    use:wheel
    onkeydown={keydown}
    onfocus={redraw}
    onblur={redraw}
    onpointerdown={down}
    onpointermove={move}
    onpointerup={up}
    onpointercancel={cancel}
    onpointerleave={() => (hovered = null)}
  ></canvas>
  <canvas class="names" bind:this={names} aria-hidden="true"></canvas>
  <p class="said" aria-live="polite" data-testid="graph-said">{said}</p>
</div>

<style>
  .area {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow: hidden;
    background: inherit;
  }

  canvas {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    touch-action: none;
  }

  canvas.pointing {
    cursor: pointer;
  }

  .names {
    pointer-events: none;
  }

  p {
    margin: 0;
    padding: 16px;
    color: var(--muted);
  }

  .said {
    position: absolute;
    width: 1px;
    height: 1px;
    padding: 0;
    overflow: hidden;
    clip-path: inset(50%);
  }
</style>
