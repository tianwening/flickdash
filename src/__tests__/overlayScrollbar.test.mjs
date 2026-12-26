import assert from "node:assert/strict";
import test from "node:test";

import { computeScrollbarMetrics, computeThumbOffset } from "../lib/overlayScrollbar.ts";

test("returns non-scrollable when content fits in viewport", () => {
  const metrics = computeScrollbarMetrics(400, 400, 0);
  assert.equal(metrics.scrollable, false);
  assert.equal(metrics.thumbHeight, 0);
});

test("caps thumb height for short overflow lists and respects footer bottom inset", () => {
  const metrics = computeScrollbarMetrics(400, 600, 0, 6, 52);
  assert.equal(metrics.scrollable, true);
  assert.equal(metrics.trackHeight, 342);
  assert.equal(metrics.thumbHeight, 32);
  assert.equal(metrics.thumbTop, 2);
});

test("floors thumb height for very long lists and clamps macOS overscroll bounce", () => {
  const topBounce = computeScrollbarMetrics(400, 20000, -40, 6, 52);
  assert.equal(topBounce.scrollable, true);
  assert.equal(topBounce.thumbHeight, 20);
  assert.equal(topBounce.thumbTop, 2);

  const bottomBounce = computeScrollbarMetrics(400, 20000, 19700, 6, 52);
  assert.equal(bottomBounce.thumbTop, 2 + bottomBounce.travel);
});

test("computeThumbOffset maps progress and clamps out-of-range scroll positions", () => {
  assert.equal(computeThumbOffset(0, 1000, 300), 2);
  assert.equal(computeThumbOffset(500, 1000, 300), 152);
  assert.equal(computeThumbOffset(1200, 1000, 300), 302);
  assert.equal(computeThumbOffset(-50, 1000, 300), 2);
  assert.equal(computeThumbOffset(100, 0, 300), 2);
});
