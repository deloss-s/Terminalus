import assert from "node:assert/strict";
import { test } from "node:test";
import { crumbs, size } from "./format.ts";

test("sizes", () => {
  assert.deepEqual([0, 1023, 1536, 20480, 5 * 1024 ** 3].map(size), ["0 Б", "1023 Б", "1,5 КБ", "20 КБ", "5,0 ГБ"]);
});

test("breadcrumbs", () => {
  assert.deepEqual(crumbs("/"), [{ name: "/", path: "/" }]);
  assert.deepEqual(crumbs("/srv/my files").at(-1), { name: "my files", path: "/srv/my files" });
});
