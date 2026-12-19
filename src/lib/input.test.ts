import assert from "node:assert/strict";
import { test } from "node:test";
import { diffInput, keySequence, withMods } from "./input.ts";

test("special keys", () => {
  assert.equal(keySequence("ArrowUp"), "\x1b[A");
  assert.equal(keySequence("ArrowUp", {}, true), "\x1bOA");
  assert.equal(keySequence("ArrowLeft", { ctrl: true }, true), "\x1b[1;5D");
  assert.equal(keySequence("Tab", { shift: true }), "\x1b[Z");
  assert.equal(keySequence("Delete"), "\x1b[3~");
  assert.equal(keySequence("F1"), "\x1bOP");
  assert.equal(keySequence("a"), null);
});

test("modifiers", () => {
  assert.equal(withMods("c", { ctrl: true }), "\x03");
  assert.equal(withMods("[", { ctrl: true }), "\x1b");
  assert.equal(withMods(" ", { ctrl: true }), "\0");
  assert.equal(withMods("b", { alt: true }), "\x1bb");
  assert.equal(withMods("я", { ctrl: true }), "я");
});

test("input diff", () => {
  assert.deepEqual(diffInput("  ", "  l"), { erase: 0, text: "l" });
  assert.deepEqual(diffInput("  teh", "  the "), { erase: 2, text: "he " });
  assert.deepEqual(diffInput("  ", " "), { erase: 1, text: "" });
  assert.deepEqual(diffInput(" a😀", " a"), { erase: 1, text: "" });
});
