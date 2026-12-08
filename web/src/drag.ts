// Moving and resizing shapes as arithmetic on boxes (EMU), separate from
// the pointer handling so it can be tested.

export interface Box {
  x: number;
  y: number;
  w: number;
  h: number;
}

/** Handles: corners and edge midpoints, named by compass direction. */
export const HANDLES = ['nw', 'n', 'ne', 'e', 'se', 's', 'sw', 'w'] as const;
export type Handle = (typeof HANDLES)[number];

/** The box after dragging `handle` by (dx, dy). Shift keeps the aspect ratio. */
export function resize(b: Box, handle: Handle, dx: number, dy: number, keepAspect = false, min = 0): Box {
  let { x, y, w, h } = b;
  if (handle.includes('w')) {
    x += dx;
    w -= dx;
  }
  if (handle.includes('e')) w += dx;
  if (handle.includes('n')) {
    y += dy;
    h -= dy;
  }
  if (handle.includes('s')) h += dy;
  if (keepAspect && b.w > 0 && b.h > 0 && handle.length === 2) {
    const s = Math.max(w / b.w, h / b.h);
    const nw = b.w * s, nh = b.h * s;
    if (handle.includes('w')) x = b.x + b.w - nw;
    if (handle.includes('n')) y = b.y + b.h - nh;
    w = nw;
    h = nh;
  }
  // Dragging past the opposite edge flips the box rather than inverting it.
  if (w < min) {
    if (handle.includes('w')) x = b.x + b.w - min;
    w = Math.max(w, min);
  }
  if (h < min) {
    if (handle.includes('n')) y = b.y + b.h - min;
    h = Math.max(h, min);
  }
  return { x: Math.round(x), y: Math.round(y), w: Math.round(w), h: Math.round(h) };
}

/** The box moved by (dx, dy). */
export function move(b: Box, dx: number, dy: number): Box {
  return { x: Math.round(b.x + dx), y: Math.round(b.y + dy), w: b.w, h: b.h };
}

/** Where a slide dropped at `y` in a list of item tops goes (an index to move to). */
export function dropIndex(tops: number[], heights: number[], y: number, from: number): number {
  let i = 0;
  while (i < tops.length && y > tops[i] + heights[i] / 2) i++;
  // Removing the dragged slide first shifts the later indices down by one.
  return i > from ? i - 1 : i;
}
