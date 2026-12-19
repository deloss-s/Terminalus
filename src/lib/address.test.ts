import assert from "node:assert/strict";
import { test } from "node:test";
import { parseTarget } from "./address.ts";

test("quick connect addresses", () => {
  const t = (username: string, address: string, port: number) => ({ username, address, port });
  assert.deepEqual(parseTarget("root@10.0.0.1"), t("root", "10.0.0.1", 22));
  assert.deepEqual(parseTarget(" ssh me@nas.local -p 2222 "), t("me", "nas.local", 2222));
  assert.deepEqual(parseTarget("ssh -p 2222 me@nas"), t("me", "nas", 2222));
  assert.deepEqual(parseTarget("me@[fe80::1]:23"), t("me", "fe80::1", 23));
  for (const bad of ["nas", "a b", "root@", "me@nas:99999", ""]) assert.equal(parseTarget(bad), null, bad);
});
