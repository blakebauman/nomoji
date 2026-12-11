/** How a diagram is placed in its frame: `frame = diagram * scale + (x, y)`, in pixels. */
export interface Zoom {
  scale: number;
  x: number;
  y: number;
}

/** How big a diagram is when all of it shows, and how tall its frame may become. */
export interface Size {
  width: number;
  height: number;
  tallest: number;
}

export const FIT: Zoom = { scale: 1, x: 0, y: 0 };
const CLOSEST = 8;

/** How tall the frame is. It grows with the diagram, for a while. */
export function frameHeight({ scale }: Zoom, { height, tallest }: Size): number {
  return Math.max(height, Math.min(height * scale, tallest));
}

/** Keeps the diagram over all of its frame. */
export function within(zoom: Zoom, size: Size): Zoom {
  const scale = Math.min(CLOSEST, Math.max(1, zoom.scale));
  const keep = (at: number, least: number) => Math.min(0, Math.max(least, at));
  return {
    scale,
    x: keep(zoom.x, size.width * (1 - scale)),
    y: keep(zoom.y, frameHeight({ ...zoom, scale }, size) - size.height * scale),
  };
}

/** Zooms by `factor`, so that what is at a point of the frame stays there. */
export function zoomBy(zoom: Zoom, factor: number, x: number, y: number, size: Size): Zoom {
  const scale = Math.min(CLOSEST, Math.max(1, zoom.scale * factor));
  const by = scale / zoom.scale;
  return within({ scale, x: x - (x - zoom.x) * by, y: y - (y - zoom.y) * by }, size);
}

/** How far a button goes. */
const STEP = 1.4;
/** How far the arrow keys move a diagram, in pixels. */
const MOVE = 60;
/** How far the pointer can move in a click, in pixels. */
const STILL = 4;

const STYLE = `
:host { position: relative; display: block; }
.picture { transform-origin: 0 0; }
:host([data-zoomed]) .picture { cursor: grab; }
:host([data-moving]) .picture { cursor: grabbing; }
.controls {
  position: absolute; top: 6px; right: 6px; display: flex; gap: 2px; padding: 3px;
  border: 1px solid var(--line); border-radius: 999px; background: var(--popover);
  opacity: 0; transition: opacity 120ms;
}
:host(:hover) .controls, .controls:focus-within { opacity: 1; }
button {
  min-width: 28px; height: 26px; padding: 0 8px; border: 0; border-radius: 999px;
  background: none; color: var(--ink); font: 500 13px / 1 var(--sans); cursor: default;
}
button:hover:not([aria-disabled="true"]) { background: var(--hover); }
button:focus-visible { outline: 2px solid var(--accent); }
button[aria-disabled="true"] { color: var(--muted); opacity: 0.5; }
@media (prefers-reduced-motion: reduce) { .controls { transition: none; } }
`;

export interface Zoomable {
  /** Shows a diagram, placed as the last one was. */
  show(diagram: HTMLElement): void;
  stop(): void;
}

/** Lets the diagram in `place` be zoomed and moved. */
export function zoomable(
  place: HTMLElement,
  start: Zoom,
  onChange: (zoom: Zoom) => void,
): Zoomable {
  const root = place.attachShadow({ mode: "open" });
  const style = document.createElement("style");
  style.textContent = STYLE;
  const picture = document.createElement("div");
  picture.className = "picture";
  const controls = document.createElement("div");
  controls.className = "controls";
  controls.setAttribute("role", "group");
  controls.ariaLabel = "Zoom";
  root.append(style, picture, controls);

  let zoom = start;

  function size(): Size {
    return {
      width: place.clientWidth,
      // Transforms don't change these.
      height: picture.offsetHeight,
      tallest: Math.round(window.innerHeight * 0.6),
    };
  }

  function look() {
    const sizes = size();
    // It has no size until it is in the page.
    if (sizes.width === 0 || sizes.height === 0) return;
    zoom = within(zoom, sizes);
    const zoomed = zoom.scale > 1;
    place.toggleAttribute("data-zoomed", zoomed);
    place.style.height = zoomed ? `${frameHeight(zoom, sizes)}px` : "";
    picture.style.transform = zoomed
      ? `translate(${zoom.x}px, ${zoom.y}px) scale(${zoom.scale})`
      : "";
    // One that is disabled would lose the keyboard.
    closer.ariaDisabled = String(zoom.scale >= CLOSEST);
    farther.ariaDisabled = String(!zoomed);
    fit.ariaDisabled = String(!zoomed);
  }

  function change(next: Zoom) {
    zoom = next;
    look();
    onChange(zoom);
  }

  function zoomAt(factor: number, clientX: number, clientY: number) {
    const { left, top } = place.getBoundingClientRect();
    change(zoomBy(zoom, factor, clientX - left, clientY - top, size()));
  }

  function zoomMiddle(factor: number) {
    const sizes = size();
    change(zoomBy(zoom, factor, sizes.width / 2, frameHeight(zoom, sizes) / 2, sizes));
  }

  function move(x: number, y: number) {
    change(within({ ...zoom, x: zoom.x + x, y: zoom.y + y }, size()));
  }

  function button(text: string, label: string, run: () => void) {
    const made = document.createElement("button");
    made.type = "button";
    made.textContent = text;
    made.ariaLabel = label;
    made.title = label;
    made.addEventListener("click", run);
    controls.append(made);
    return made;
  }
  const farther = button("−", "Zoom out", () => zoomMiddle(1 / STEP));
  const fit = button("Fit", "Show all of the diagram", () => change(FIT));
  const closer = button("+", "Zoom in", () => zoomMiddle(STEP));

  // Pressing a button is not a click on the diagram, which shows its source.
  controls.addEventListener("mousedown", (event) => event.stopPropagation());
  controls.addEventListener("keydown", (event) => {
    const moves: Record<string, [number, number]> = {
      ArrowLeft: [MOVE, 0],
      ArrowRight: [-MOVE, 0],
      ArrowUp: [0, MOVE],
      ArrowDown: [0, -MOVE],
    };
    const by = moves[event.key];
    if (!by || zoom.scale === 1) return;
    event.preventDefault();
    event.stopPropagation();
    move(...by);
  });

  place.addEventListener(
    "wheel",
    (event) => {
      // A pinch counts as holding Ctrl. Without either, this scrolls the note.
      if (!event.ctrlKey && !event.metaKey) return;
      event.preventDefault();
      zoomAt(Math.exp(-event.deltaY * 0.01), event.clientX, event.clientY);
    },
    { passive: false },
  );

  // A pinch in WebKit, which is what the app runs in on a Mac.
  let pinched = 1;
  type Gesture = Event & { scale: number; clientX: number; clientY: number };
  place.addEventListener("gesturestart", (event) => {
    event.preventDefault();
    pinched = 1;
  });
  place.addEventListener("gesturechange", (event) => {
    event.preventDefault();
    const { scale, clientX, clientY } = event as Gesture;
    zoomAt(scale / pinched, clientX, clientY);
    pinched = scale;
  });

  // Dragging moves a diagram that is zoomed, and clicking it still shows its source.
  let passing = false;
  let drop: (() => void) | null = null;
  picture.addEventListener("mousedown", (event) => {
    if (passing || event.button !== 0 || zoom.scale === 1) return;
    event.preventDefault();
    event.stopPropagation();
    drop?.();
    let at = { x: event.clientX, y: event.clientY };
    let moved = false;
    const moving = (next: MouseEvent) => {
      if (!moved && Math.hypot(next.clientX - at.x, next.clientY - at.y) < STILL) return;
      moved = true;
      place.toggleAttribute("data-moving", true);
      move(next.clientX - at.x, next.clientY - at.y);
      at = { x: next.clientX, y: next.clientY };
    };
    const up = () => {
      drop?.();
      if (moved) return;
      passing = true;
      picture.dispatchEvent(
        new MouseEvent("mousedown", { bubbles: true, composed: true, cancelable: true }),
      );
      passing = false;
    };
    drop = () => {
      window.removeEventListener("mousemove", moving);
      window.removeEventListener("mouseup", up);
      place.toggleAttribute("data-moving", false);
      drop = null;
    };
    window.addEventListener("mousemove", moving);
    window.addEventListener("mouseup", up);
  });

  // The first time is when it gets a place in the page.
  const resized = new ResizeObserver(look);
  resized.observe(picture);

  return {
    show(diagram) {
      picture.replaceChildren(diagram);
      look();
    },
    stop() {
      drop?.();
      resized.disconnect();
    },
  };
}
