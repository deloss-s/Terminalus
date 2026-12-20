import assert from "node:assert/strict";
import { test } from "node:test";
import { beside, half, ids, layout, sideAt, without, type Pane } from "./split.ts";

test("building and taking apart", () => {
  let p: Pane = beside(1, 1, 2, "right");
  assert.deepEqual(p, { row: true, at: 0.5, a: 1, b: 2 });
  p = beside(p, 2, 3, "top");
  assert.deepEqual(ids(p), [1, 3, 2]);
  assert.deepEqual(without(p, 3), { row: true, at: 0.5, a: 1, b: 2 });
  assert.deepEqual(without(p, 1), { row: false, at: 0.5, a: 3, b: 2 });
  assert.equal(without(without(p, 1)!, 2), 3);
  assert.equal(without(3, 3), null);
});

test("layout covers the area", () => {
  const { panes, bars } = layout({ row: true, at: 0.25, a: 1, b: { row: false, at: 0.5, a: 2, b: 3 } });
  assert.deepEqual(panes.get(1), { x: 0, y: 0, w: 0.25, h: 1 });
  assert.deepEqual(panes.get(3), { x: 0.25, y: 0.5, w: 0.75, h: 0.5 });
  assert.equal(bars.length, 2);
  assert.deepEqual(bars[1].area, { x: 0.25, y: 0, w: 0.75, h: 1 });
});

test("sides", () => {
  assert.equal(sideAt(0.1, 0.5, 1000, 700), "left");
  assert.equal(sideAt(0.5, 0.9, 1000, 700), "bottom");
  assert.equal(sideAt(0.1, 0.4, 360, 700), "top"); // two narrow columns are useless
  assert.equal(sideAt(0.9, 0.05, 840, 200), "right"); // so are two low rows
  assert.deepEqual(half({ x: 0.5, y: 0, w: 0.5, h: 1 }, "bottom"), { x: 0.5, y: 0.5, w: 0.5, h: 0.5 });
});
