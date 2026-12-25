// Rectangles are `{ x, y, w, h }` in pixels of the picture, as in the engine.

export const right = (r) => r.x + r.w;
export const bottom = (r) => r.y + r.h;
export const area = (r) => r.w * r.h;
export const same = (a, b) => a.x === b.x && a.y === b.y && a.w === b.w && a.h === b.h;

export function fromCorners(x0, y0, x1, y1) {
  const x = Math.floor(Math.min(x0, x1));
  const y = Math.floor(Math.min(y0, y1));
  return { x, y, w: Math.ceil(Math.max(x0, x1)) - x, h: Math.ceil(Math.max(y0, y1)) - y };
}

/** The parts of `r` outside `m`. */
function subtract(r, m) {
  const x = Math.max(r.x, m.x);
  const y = Math.max(r.y, m.y);
  const x1 = Math.min(right(r), right(m));
  const y1 = Math.min(bottom(r), bottom(m));
  if (x1 <= x || y1 <= y) return [r];
  return [
    { x: r.x, y: r.y, w: r.w, h: y - r.y },
    { x: r.x, y: y1, w: r.w, h: bottom(r) - y1 },
    { x: r.x, y, w: x - r.x, h: y1 - y },
    { x: x1, y, w: right(r) - x1, h: y1 - y },
  ].filter((p) => p.w > 0 && p.h > 0);
}

/** Whether a good part of `r` is outside every mask (`hints::visible`). */
export function visible(r, masks) {
  let left = [r];
  for (const m of masks) left = left.flatMap((p) => subtract(p, m));
  return left.reduce((n, p) => n + area(p), 0) * 4 > area(r);
}
