import assert from "node:assert/strict";
import { test } from "node:test";
import type { Host } from "./api.ts";
import { moved, sortGroups, sortHosts } from "./order.ts";

const host = (id: string, group = "") => ({ id, label: id, group }) as Host;

test("groups: the user's order, then new ones by name, then no group", () => {
  assert.deepEqual(sortGroups(["", "b", "a", "b"], []), ["a", "b", ""]);
  assert.deepEqual(sortGroups(["", "a", "b", "c"], ["c", "gone", "a"]), ["c", "a", "b", ""]);
  assert.deepEqual(sortGroups(["a", "", "b"], ["", "a"]), ["", "a", "b"]);
});

test("hosts: grouped, the user's order, then new ones by name", () => {
  const hosts = [host("n10"), host("n2"), host("x", "g"), host("y", "g"), host("a", "g")];
  assert.deepEqual(sortHosts(hosts, ["g", ""], ["y", "x"]).map((h) => h.id), ["y", "x", "a", "n2", "n10"]);
});

test("moving", () => {
  const list = ["a", "b", "c"];
  assert.deepEqual(moved(list, "a", "c", false), ["b", "a", "c"]);
  assert.deepEqual(moved(list, "a", "c", true), ["b", "c", "a"]);
  assert.deepEqual(moved(list, "c", "a", false), ["c", "a", "b"]);
  assert.deepEqual(moved(list, "b", "b", true), list);
  assert.deepEqual(moved(list, "b", "gone", true), list);
});
