import assert from "node:assert/strict";
import { test } from "node:test";
import { crumbs, size } from "./format.ts";

test("sizes", () => {
  assert.deepEqual([0, 1023, 1536, 20480, 5 * 1024 ** 3].map(size), ["0 B", "1023 B", "1.5 KB", "20 KB", "5.0 GB"]);
});

test("breadcrumbs", () => {
  assert.deepEqual(crumbs("/"), [{ name: "/", path: "/" }]);
  assert.deepEqual(crumbs("/srv/my files").at(-1), { name: "my files", path: "/srv/my files" });
});
