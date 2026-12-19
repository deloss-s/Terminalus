// Keyboard helpers for touch screens, where the terminal's own input handling
// breaks on composing keyboards (Gboard, Samsung Keyboard).

export type Mods = { ctrl?: boolean; alt?: boolean; shift?: boolean };

const LETTER: Record<string, string> = {
  ArrowUp: "A",
  ArrowDown: "B",
  ArrowRight: "C",
  ArrowLeft: "D",
  End: "F",
  Home: "H",
  F1: "P",
  F2: "Q",
  F3: "R",
  F4: "S",
};
const TILDE: Record<string, number> = {
  Insert: 2,
  Delete: 3,
  PageUp: 5,
  PageDown: 6,
  F5: 15,
  F6: 17,
  F7: 18,
  F8: 19,
  F9: 20,
  F10: 21,
  F11: 23,
  F12: 24,
};

/** The bytes a named key sends, or null if it is not a special key. */
export function keySequence(key: string, mods: Mods = {}, appCursor = false): string | null {
  const alt = mods.alt ? "\x1b" : "";
  if (key === "Enter") return alt + "\r";
  if (key === "Escape") return alt + "\x1b";
  if (key === "Backspace") return alt + (mods.ctrl ? "\b" : "\x7f");
  if (key === "Tab") return mods.shift ? "\x1b[Z" : alt + "\t";
  const code = 1 + (mods.shift ? 1 : 0) + (mods.alt ? 2 : 0) + (mods.ctrl ? 4 : 0);
  if (LETTER[key]) {
    if (code > 1) return `\x1b[1;${code}${LETTER[key]}`;
    const ss3 = key.startsWith("F") || appCursor;
    return (ss3 ? "\x1bO" : "\x1b[") + LETTER[key];
  }
  if (TILDE[key]) return `\x1b[${TILDE[key]}${code > 1 ? `;${code}` : ""}~`;
  return null;
}

/** Applies Ctrl and Alt to typed text. */
export function withMods(text: string, mods: Mods): string {
  if (mods.ctrl && text.length === 1) {
    const c = text.toUpperCase().charCodeAt(0);
    if (text === " ") text = "\0";
    else if (text === "?") text = "\x7f";
    else if (c >= 64 && c <= 95) text = String.fromCharCode(c - 64);
  }
  return (mods.alt ? "\x1b" : "") + text;
}

/**
 * What to send when the field goes from `before` to `after`: one DEL per
 * removed character, then the new text. Works whatever the keyboard did to
 * get there (autocorrect, composition, swipe typing).
 */
export function diffInput(before: string, after: string): { erase: number; text: string } {
  const a = Array.from(before);
  const b = Array.from(after);
  let same = 0;
  while (same < a.length && same < b.length && a[same] === b[same]) same++;
  return { erase: a.length - same, text: b.slice(same).join("") };
}
