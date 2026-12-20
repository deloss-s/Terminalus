/** The app's own colours (see app.css) made out of a terminal colour scheme. */
import { isLight, type Scheme } from "./palette.ts";

type Rgb = [number, number, number];

const parse = (hex: string): Rgb => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16)) as Rgb;
const hex = (c: Rgb) => `#${c.map((v) => Math.round(v).toString(16).padStart(2, "0")).join("")}`;

/** `part` is how much of `b` goes in, 0 to 1. */
export function mix(a: string, b: string, part: number): string {
  const [x, y] = [parse(a), parse(b)];
  return hex(x.map((v, i) => v + (y[i] - v) * part) as Rgb);
}

export function luminance(color: string): number {
  const [r, g, b] = parse(color).map((v) => (v / 255 <= 0.04045 ? v / 255 / 12.92 : ((v / 255 + 0.055) / 1.055) ** 2.4));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

export function contrast(a: string, b: string): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}

/** Pushes a colour away from the background until it can be read. */
function readable(color: string, on: string, ratio: number, towards: string): string {
  for (let part = 0; part < 1; part += 0.04) {
    const c = mix(color, towards, part);
    if (contrast(c, on) >= ratio) return c;
  }
  return towards;
}

export const TOKENS = [
  "bg", "deep", "surface", "raised", "line", "hover", "text", "muted", "accent", "fill", "accent-hover", "on-accent",
  "pink", "danger", "ok", "scrim", "tint",
] as const;

export function tokens({ theme }: Scheme): Record<(typeof TOKENS)[number], string> {
  const [bg, fg] = [theme.background!, theme.foreground!];
  const light = isLight(bg);
  const far = light ? "#000000" : "#ffffff";
  const raised = mix(bg, fg, light ? 0.12 : 0.13);
  // The worst background that text can have.
  const read = (color: string, ratio = 4.5) => readable(color, raised, ratio, far);
  const fill = theme.blue!;
  const ink = contrast("#0b0b12", fill) >= contrast("#ffffff", fill) ? "#0b0b12" : "#ffffff";
  const deep = light ? mix(bg, fg, 0.06) : mix(bg, "#000000", 0.24);
  return {
    bg,
    deep,
    raised,
    surface: light ? mix(bg, "#ffffff", 0.65) : mix(bg, fg, 0.06),
    line: mix(bg, fg, 0.22),
    hover: mix(bg, fg, 0.2),
    text: read(fg, 7),
    muted: read(mix(fg, bg, 0.35)),
    accent: read(fill),
    fill,
    "accent-hover": mix(fill, ink === "#ffffff" ? "#000000" : "#ffffff", 0.2),
    "on-accent": ink,
    pink: read(theme.magenta!),
    danger: read(theme.red!),
    ok: read(theme.cyan!, 3),
    scrim: `${deep}df`,
    tint: light ? "58%" : "100%",
  };
}
