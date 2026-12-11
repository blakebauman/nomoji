/** Panes in rows and columns. These are never changed, only replaced. */
export type Layout<P> = { pane: P } | Split<P>;

export interface Split<P> {
  /** Whether one is above the other. */
  vertical: boolean;
  children: Layout<P>[];
  /** How much each gets. They add up to 1. */
  sizes: number[];
}

/** Parts of the whole, from 0 to 1. */
export interface Rect {
  left: number;
  top: number;
  width: number;
  height: number;
}

/** What is between two children of a split. */
export interface Divider<P> {
  split: Split<P>;
  /** The child before it. */
  index: number;
  /** Where the split is. */
  within: Rect;
  rect: Rect;
}

/** The least that a pane can be, in pixels. */
export const LEAST_PANE = { width: 160, height: 120 };

/** The least room that shows every pane, in pixels. */
export function leastRoom<P>(layout: Layout<P>): { width: number; height: number } {
  if ("pane" in layout) return LEAST_PANE;
  const inside = layout.children.map(leastRoom);
  const [widths, heights] = [inside.map(({ width }) => width), inside.map(({ height }) => height)];
  const sum = (all: number[]) => all.reduce((total, one) => total + one, 0);
  return layout.vertical
    ? { width: Math.max(...widths), height: sum(heights) }
    : { width: sum(widths), height: Math.max(...heights) };
}

/** The least that a pane gets of its split. */
const MIN = 0.1;

export function panesIn<P>(layout: Layout<P>): P[] {
  return "pane" in layout ? [layout.pane] : layout.children.flatMap(panesIn);
}

/** Puts `added` after `pane`. */
export function splitPane<P>(layout: Layout<P>, pane: P, added: P, vertical: boolean): Layout<P> {
  if ("pane" in layout) {
    if (layout.pane !== pane) return layout;
    return { vertical, children: [layout, { pane: added }], sizes: [0.5, 0.5] };
  }
  const at = layout.children.findIndex((child) => "pane" in child && child.pane === pane);
  if (at >= 0 && layout.vertical === vertical) {
    const half = (layout.sizes[at] ?? 0) / 2;
    const children = layout.children.toSpliced(at + 1, 0, { pane: added });
    return { vertical, children, sizes: layout.sizes.toSpliced(at, 1, half, half) };
  }
  const children = layout.children.map((child) => splitPane(child, pane, added, vertical));
  return { ...layout, children };
}

/** `null` if nothing is left. */
export function removePane<P>(layout: Layout<P>, pane: P): Layout<P> | null {
  if ("pane" in layout) return layout.pane === pane ? null : layout;
  return makeSplit(
    layout.vertical,
    layout.children.map((child) => removePane(child, pane)),
    layout.sizes,
  );
}

/** A split of those children that are there, which share out the room of any that are not. */
export function makeSplit<P>(
  vertical: boolean,
  children: (Layout<P> | null)[],
  sizes: number[],
): Layout<P> | null {
  const kept: Layout<P>[] = [];
  const room: number[] = [];
  children.forEach((child, index) => {
    if (!child) return;
    const size = Math.max(sizes[index] ?? 0, Number.EPSILON);
    if (!("pane" in child) && child.vertical === vertical) {
      kept.push(...child.children);
      room.push(...child.sizes.map((part) => part * size));
    } else {
      kept.push(child);
      room.push(size);
    }
  });
  const [first] = kept;
  if (kept.length < 2) return first ?? null;
  const total = room.reduce((sum, size) => sum + size, 0);
  return { vertical, children: kept, sizes: room.map((size) => size / total) };
}

/** Moves the divider after child `index` of `split`, by a part of the split. */
export function resize<P>(
  layout: Layout<P>,
  split: Split<P>,
  index: number,
  by: number,
): Layout<P> {
  if ("pane" in layout) return layout;
  if (layout !== split) {
    const children = layout.children.map((child) => resize(child, split, index, by));
    return { ...layout, children };
  }
  const [before = 0, after = 0] = layout.sizes.slice(index, index + 2);
  const least = Math.min(MIN, before, after);
  const moved = Math.max(least - before, Math.min(by, after - least));
  return { ...layout, sizes: layout.sizes.toSpliced(index, 2, before + moved, after - moved) };
}

const WHOLE: Rect = { left: 0, top: 0, width: 1, height: 1 };

/** Where everything goes. */
export function arrange<P>(
  layout: Layout<P>,
  within = WHOLE,
): { panes: { pane: P; rect: Rect }[]; dividers: Divider<P>[] } {
  if ("pane" in layout) return { panes: [{ pane: layout.pane, rect: within }], dividers: [] };
  const { left, top, width, height } = within;
  const panes: { pane: P; rect: Rect }[] = [];
  const dividers: Divider<P>[] = [];
  let at = 0;
  layout.children.forEach((child, index) => {
    const size = layout.sizes[index] ?? 0;
    if (index > 0) {
      const rect = layout.vertical
        ? { left, top: top + at * height, width, height: 0 }
        : { left: left + at * width, top, width: 0, height };
      dividers.push({ split: layout, index: index - 1, within, rect });
    }
    const rect = layout.vertical
      ? { left, top: top + at * height, width, height: size * height }
      : { left: left + at * width, top, width: size * width, height };
    const inside = arrange(child, rect);
    panes.push(...inside.panes);
    dividers.push(...inside.dividers);
    at += size;
  });
  return { panes, dividers };
}
