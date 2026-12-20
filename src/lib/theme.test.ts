import assert from "node:assert/strict";
import { test } from "node:test";
import { find, isLight, palette, schemes } from "./palette.ts";
import { contrast, tokens } from "./theme.ts";

test("every scheme makes a readable app", () => {
  for (const s of schemes) {
    const t = tokens(s);
    for (const on of [t.bg, t.deep, t.surface, t.raised]) {
      for (const name of ["text", "muted", "accent", "pink", "danger"] as const)
        assert.ok(contrast(t[name], on) >= 4.4, `${s.name}: ${name} ${t[name]} on ${on} is ${contrast(t[name], on).toFixed(2)}`);
    }
    assert.ok(contrast(t["on-accent"], t.fill) >= 4.4, `${s.name}: button`);
  }
});

test("there are light and dark schemes, the own ones first", () => {
  const light = schemes.filter((s) => isLight(s.theme.background!)).map((s) => s.id);
  assert.deepEqual(light, ["terminalus-light", "catppuccin-latte", "gruvbox-light", "rose-pine-dawn", "solarized-light"]);
  assert.equal(schemes[0].id, "terminalus-dark");
});

test("the terminal ignores the app's theme unless told to match it", () => {
  const app = find("catppuccin-latte")!;
  assert.equal(palette("nord", app), find("nord")!.theme);
  assert.equal(palette("", app), find("terminalus-dark")!.theme);
  assert.equal(palette("auto", app), app.theme);
});
