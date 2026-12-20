/** Tabs shown side by side: a tree whose leaves are tab ids. */
export type Split = { /** Side by side, or one above the other. */ row: boolean; /** Share of the first part. */ at: number; a: Pane; b: Pane };
export type Pane = number | Split;
export type Side = "left" | "right" | "top" | "bottom";
/** In fractions of the whole area. */
export type Rect = { x: number; y: number; w: number; h: number };

export const ids = (pane: Pane): number[] => (typeof pane === "number" ? [pane] : [...ids(pane.a), ...ids(pane.b)]);

/** Takes a tab out; its neighbour gets the space. */
export function without(pane: Pane, id: number): Pane | null {
  if (typeof pane === "number") return pane === id ? null : pane;
  const [a, b] = [without(pane.a, id), without(pane.b, id)];
  if (a === null || b === null) return a ?? b;
  return { ...pane, a, b };
}

/** Puts a tab beside another one, halving its space. */
export function beside(pane: Pane, target: number, id: number, side: Side): Pane {
  if (typeof pane !== "number") return { ...pane, a: beside(pane.a, target, id, side), b: beside(pane.b, target, id, side) };
  if (pane !== target) return pane;
  const first = side === "left" || side === "top";
  return { row: side === "left" || side === "right", at: 0.5, a: first ? id : pane, b: first ? pane : id };
}

export type Bar = { split: Split; /** The area the split divides. */ area: Rect };

export function layout(pane: Pane, area: Rect = { x: 0, y: 0, w: 1, h: 1 }): { panes: Map<number, Rect>; bars: Bar[] } {
  if (typeof pane === "number") return { panes: new Map([[pane, area]]), bars: [] };
  const { x, y, w, h } = area;
  const a = pane.row ? { x, y, w: w * pane.at, h } : { x, y, w, h: h * pane.at };
  const b = pane.row ? { x: x + a.w, y, w: w - a.w, h } : { x, y: y + a.h, w, h: h - a.h };
  const [one, two] = [layout(pane.a, a), layout(pane.b, b)];
  return { panes: new Map([...one.panes, ...two.panes]), bars: [{ split: pane, area }, ...one.bars, ...two.bars] };
}

export function half({ x, y, w, h }: Rect, side: Side): Rect {
  if (side === "left" || side === "right") return { x: side === "left" ? x : x + w / 2, y, w: w / 2, h };
  return { x, y: side === "top" ? y : y + h / 2, w, h: h / 2 };
}

/**
 * The nearest edge of a pane to a point. `px`, `py` are 0..1 inside it, `width`
 * and `height` its size in pixels: a half too small to use is not offered.
 */
export function sideAt(px: number, py: number, width: number, height: number): Side {
  const rows = height < 240 ? Infinity : Math.min(py, 1 - py);
  const columns = width < 440 && rows !== Infinity ? Infinity : Math.min(px, 1 - px);
  if (columns <= rows) return px < 0.5 ? "left" : "right";
  return py < 0.5 ? "top" : "bottom";
}
