/** How far apart linked notes try to be. */
const LENGTH = 40;
/** How strongly notes push each other apart. */
const PUSH = 60;
/** How strongly notes are drawn to the middle. */
const PULL = 0.05;
/** How much of their speed notes keep. */
const GLIDE = 0.6;
/** Past which heat the layout is done. */
const COLD = 0.001;
/** It takes about 300 steps to cool from 1. */
const COOLING = 1 - COLD ** (1 / 300);
/** Notes are treated as one if they are this much further away than the space they take up. */
const THETA = 0.9;
/** Notes in the same place would divide the space for ever. */
const MAX_DEPTH = 32;

/** Arranges a graph, as if links were springs and notes pushed each other away. */
export class Layout {
  readonly x: Float64Array;
  readonly y: Float64Array;
  readonly #vx: Float64Array;
  readonly #vy: Float64Array;
  readonly #links: Uint32Array;
  readonly #degree: Uint32Array;
  readonly #space: Space;
  #heat = 1;
  /** The node that is being dragged. */
  #held: { node: number; x: number; y: number } | null = null;

  /** `start` has two numbers for each node: where it was, or `NaN` if it is new. */
  constructor(count: number, links: Uint32Array, start?: Float32Array) {
    this.x = new Float64Array(count);
    this.y = new Float64Array(count);
    this.#vx = new Float64Array(count);
    this.#vy = new Float64Array(count);
    this.#links = links;
    this.#degree = new Uint32Array(count);
    this.#space = new Space(count);
    for (const node of links) this.#degree[node] = at(this.#degree, node) + 1;
    let known = 0;
    for (let node = 0; node < count; node++) {
      const x = start?.[node * 2] ?? Number.NaN;
      const y = start?.[node * 2 + 1] ?? Number.NaN;
      if (Number.isFinite(x) && Number.isFinite(y)) {
        this.x[node] = x;
        this.y[node] = y;
        known++;
      } else {
        // A spiral that fills a circle evenly.
        const distance = 10 * Math.sqrt(0.5 + node);
        const angle = node * Math.PI * (3 - Math.sqrt(5));
        this.x[node] = distance * Math.cos(angle);
        this.y[node] = distance * Math.sin(angle);
      }
    }
    if (known === count) this.#heat = 0.1;
    else if (known > count / 2) this.#heat = 0.3;
  }

  get settled(): boolean {
    return this.#heat < COLD && this.#held === null;
  }

  /** Holds a node in a place. */
  hold(node: number, x: number, y: number) {
    this.#held = { node, x, y };
    this.#heat = Math.max(this.#heat, 0.3);
  }

  letGo() {
    this.#held = null;
  }

  step() {
    this.#heat -= this.#heat * COOLING;
    // While one is dragged, the others make way.
    if (this.#held) this.#heat = Math.max(this.#heat, 0.1);
    const { x, y } = this;
    const [vx, vy, heat] = [this.#vx, this.#vy, this.#heat];
    this.#spring();
    this.#space.fill(x, y);
    this.#space.push(x, y, vx, vy, PUSH * heat);
    for (let node = 0; node < x.length; node++) {
      const speedX = (at(vx, node) - at(x, node) * PULL * heat) * GLIDE;
      const speedY = (at(vy, node) - at(y, node) * PULL * heat) * GLIDE;
      vx[node] = speedX;
      vy[node] = speedY;
      x[node] = at(x, node) + speedX;
      y[node] = at(y, node) + speedY;
    }
    if (this.#held) {
      const { node } = this.#held;
      x[node] = this.#held.x;
      y[node] = this.#held.y;
      vx[node] = vy[node] = 0;
    }
  }

  #spring() {
    const { x, y } = this;
    const [vx, vy, links, degree] = [this.#vx, this.#vy, this.#links, this.#degree];
    for (let link = 0; link < links.length; link += 2) {
      const from = at(links, link);
      const to = at(links, link + 1);
      const right = at(x, to) + at(vx, to) - at(x, from) - at(vx, from) || 1e-6;
      const down = at(y, to) + at(vy, to) - at(y, from) - at(vy, from);
      const distance = Math.hypot(right, down);
      const fewest = Math.min(at(degree, from), at(degree, to));
      const pull = (((distance - LENGTH) / distance) * this.#heat) / fewest;
      // What has more links moves less.
      const share = at(degree, from) / (at(degree, from) + at(degree, to));
      vx[to] = at(vx, to) - right * pull * share;
      vy[to] = at(vy, to) - down * pull * share;
      vx[from] = at(vx, from) + right * pull * (1 - share);
      vy[from] = at(vy, from) + down * pull * (1 - share);
    }
  }
}

function at(array: Float64Array | Uint32Array | Int32Array, index: number): number {
  return array[index] as number;
}

/** Divides space into quarters again and again, to push many nodes apart quickly. */
class Space {
  // Each cell has four children, or a node, or neither. Cells are numbers, and the first is all.
  #children = new Int32Array(0);
  #node = new Int32Array(0);
  #count = new Float64Array(0);
  #sumX = new Float64Array(0);
  #sumY = new Float64Array(0);
  #size = new Float64Array(0);
  #cells = 0;
  #stack = new Int32Array(1024);

  constructor(count: number) {
    this.#grow(Math.max(64, count * 3));
  }

  #grow(capacity: number) {
    const more = <T extends Float64Array | Int32Array>(made: T, old: T): T => {
      made.set(old);
      return made;
    };
    this.#children = more(new Int32Array(capacity * 4), this.#children);
    this.#node = more(new Int32Array(capacity), this.#node);
    this.#count = more(new Float64Array(capacity), this.#count);
    this.#sumX = more(new Float64Array(capacity), this.#sumX);
    this.#sumY = more(new Float64Array(capacity), this.#sumY);
    this.#size = more(new Float64Array(capacity), this.#size);
  }

  #cell(size: number): number {
    if (this.#cells === this.#node.length) this.#grow(this.#cells * 2);
    const cell = this.#cells++;
    this.#children.fill(0, cell * 4, cell * 4 + 4);
    this.#node[cell] = -1;
    this.#count[cell] = this.#sumX[cell] = this.#sumY[cell] = 0;
    this.#size[cell] = size;
    return cell;
  }

  fill(x: Float64Array, y: Float64Array) {
    let [left, top, right, bottom] = [0, 0, 1, 1];
    for (let node = 0; node < x.length; node++) {
      left = Math.min(left, at(x, node));
      right = Math.max(right, at(x, node));
      top = Math.min(top, at(y, node));
      bottom = Math.max(bottom, at(y, node));
    }
    this.#cells = 0;
    const size = Math.max(right - left, bottom - top) * 1.001;
    this.#cell(size);
    for (let node = 0; node < x.length; node++) this.#insert(node, x, y, left, top, size);
  }

  #insert(node: number, x: Float64Array, y: Float64Array, left: number, top: number, size: number) {
    let cell = 0;
    for (let depth = 0; ; depth++) {
      const before = at(this.#count, cell);
      this.#count[cell] = before + 1;
      this.#sumX[cell] = at(this.#sumX, cell) + at(x, node);
      this.#sumY[cell] = at(this.#sumY, cell) + at(y, node);
      if (before === 0) {
        this.#node[cell] = node;
        return;
      }
      if (depth === MAX_DEPTH) return;
      const half = size / 2;
      const quarter = (n: number) =>
        (at(x, n) >= left + half ? 1 : 0) + (at(y, n) >= top + half ? 2 : 0);
      const there = at(this.#node, cell);
      if (there >= 0) {
        // It had one node, which goes a level down.
        this.#node[cell] = -1;
        const child = this.#cell(half);
        this.#children[cell * 4 + quarter(there)] = child;
        this.#node[child] = there;
        this.#count[child] = 1;
        this.#sumX[child] = at(x, there);
        this.#sumY[child] = at(y, there);
      }
      const which = quarter(node);
      let child = at(this.#children, cell * 4 + which);
      if (!child) {
        child = this.#cell(half);
        this.#children[cell * 4 + which] = child;
      }
      if (which & 1) left += half;
      if (which & 2) top += half;
      size = half;
      cell = child;
    }
  }

  /** Adds to the speed of each node what all the others push it by. */
  push(x: Float64Array, y: Float64Array, vx: Float64Array, vy: Float64Array, strength: number) {
    for (let node = 0; node < x.length; node++) {
      const [px, py] = [at(x, node), at(y, node)];
      let [pushX, pushY, waiting] = [0, 0, 1];
      this.#stack[0] = 0;
      while (waiting > 0) {
        const cell = at(this.#stack, --waiting);
        const count = at(this.#count, cell);
        if (count === 0 || at(this.#node, cell) === node) continue;
        const right = px - at(this.#sumX, cell) / count;
        const down = py - at(this.#sumY, cell) / count;
        const square = right * right + down * down;
        const size = at(this.#size, cell);
        let leaf = true;
        if (size * size > THETA * THETA * square) {
          for (let which = 0; which < 4; which++) {
            const child = at(this.#children, cell * 4 + which);
            if (!child) continue;
            this.#stack[waiting++] = child;
            leaf = false;
          }
        }
        if (!leaf) continue;
        // Nodes that are very close don't fly apart.
        const push = (strength * count) / Math.max(square, 1);
        pushX += (right || (node % 2 ? 1e-3 : -1e-3)) * push;
        pushY += down * push;
      }
      vx[node] = at(vx, node) + pushX;
      vy[node] = at(vy, node) + pushY;
    }
  }
}
