import type { ITheme } from "@xterm/xterm";

// The app's own pair.
const dark: ITheme = {
  background: "#11121f", foreground: "#e4e2f6", cursor: "#ff86cb", cursorAccent: "#11121f",
  selectionBackground: "#2fd3e340",
  black: "#2f3051", red: "#ff6f86", green: "#4fdc9a", yellow: "#f3c969",
  blue: "#6ea8ff", magenta: "#ff86cb", cyan: "#45d3e6", white: "#c6cde4",
  brightBlack: "#6c769a", brightRed: "#ff94a6", brightGreen: "#7deeb9", brightYellow: "#ffdd92",
  brightBlue: "#98c2ff", brightMagenta: "#ffaedd", brightCyan: "#7fe6f3", brightWhite: "#ffffff",
};

// "White" stays a readable grey: programs print plain text with it.
const light: ITheme = {
  background: "#fdfcff", foreground: "#1d1a33", cursor: "#cf2f8c", cursorAccent: "#ffffff",
  selectionBackground: "#2bcbdc44",
  black: "#1d1a33", red: "#b9203f", green: "#14713f", yellow: "#7d5600",
  blue: "#2258c0", magenta: "#b02678", cyan: "#0b6c80", white: "#555f7e",
  brightBlack: "#656f8e", brightRed: "#cb2f4f", brightGreen: "#187c47", brightYellow: "#886000",
  brightBlue: "#2c66d2", brightMagenta: "#c73189", brightCyan: "#12778c", brightWhite: "#3a4462",
};

const NAMES = ["black", "red", "green", "yellow", "blue", "magenta", "cyan", "white"] as const;
const bright = (name: string) => `bright${name[0].toUpperCase()}${name.slice(1)}`;

export type Scheme = { id: string; name: string; theme: ITheme };

/** `ansi` is the eight normal colours, then the eight bright ones. */
function scheme(id: string, name: string, background: string, foreground: string, cursor: string, ansi: string): Scheme {
  const colors = ansi.split(" ");
  const named = NAMES.flatMap((n, i) => [[n, colors[i]], [bright(n), colors[i + 8]]]);
  return {
    id,
    name,
    theme: { background, foreground, cursor, cursorAccent: background, selectionBackground: `${foreground}40`, ...Object.fromEntries(named) },
  };
}

// Colours from github.com/mbadolato/iTerm2-Color-Schemes (MIT).
export const schemes: Scheme[] = [
  { id: "terminalus-dark", name: "Terminalus Dark", theme: dark },
  { id: "terminalus-light", name: "Terminalus Light", theme: light },
  scheme("catppuccin-mocha", "Catppuccin Mocha", "#1e1e2e", "#cdd6f4", "#f5e0dc",
    "#45475a #f38ba8 #a6e3a1 #f9e2af #89b4fa #f5c2e7 #94e2d5 #bac2de #585b70 #f7aec2 #c2ecbf #fcd682 #aeccfc #f398da #b1eae1 #a6adc8"),
  scheme("catppuccin-macchiato", "Catppuccin Macchiato", "#24273a", "#cad3f5", "#f4dbd6",
    "#494d64 #ed8796 #a6da95 #eed49f #8aadf4 #f5bde6 #8bd5ca #b8c0e0 #5b6078 #f2a7b2 #bde3b0 #f4e3c1 #adc5f7 #f493da #a5ded6 #a5adcb"),
  scheme("catppuccin-frappe", "Catppuccin Frappé", "#303446", "#c6d0f5", "#f2d5cf",
    "#51576d #e78284 #a6d189 #e5c890 #8caaee #f4b8e4 #81c8be #b5bfe2 #626880 #eda0a2 #b9dba2 #ecd7ae #adc2f3 #f38ed8 #98d2ca #a5adce"),
  scheme("catppuccin-latte", "Catppuccin Latte", "#eff1f5", "#4c4f69", "#dc8a78",
    "#bcc0cc #d20f39 #40a02b #df8e1d #1e66f5 #ea76cb #179299 #5c5f77 #acb0be #e7103f #46b02f #e49931 #3878f6 #ef95d7 #19a1a8 #6c6f85"),
  scheme("tokyo-night", "Tokyo Night", "#1a1b26", "#c0caf5", "#c0caf5",
    "#15161e #f7768e #9ece6a #e0af68 #7aa2f7 #bb9af7 #7dcfff #a9b1d6 #414868 #ff899d #9fe044 #faba4a #8db0ff #c7a9ff #a4daff #c0caf5"),
  scheme("dracula", "Dracula", "#282a36", "#f8f8f2", "#f8f8f2",
    "#21222c #ff5555 #50fa7b #f1fa8c #bd93f9 #ff79c6 #8be9fd #f8f8f2 #6272a4 #ff6e6e #69ff94 #ffffa5 #d6acff #ff92df #a4ffff #ffffff"),
  scheme("nord", "Nord", "#2e3440", "#d8dee9", "#eceff4",
    "#3b4252 #bf616a #a3be8c #ebcb8b #81a1c1 #b48ead #88c0d0 #e5e9f0 #596377 #bf616a #a3be8c #ebcb8b #81a1c1 #b48ead #8fbcbb #eceff4"),
  scheme("one-dark", "One Dark", "#21252b", "#abb2bf", "#528bff",
    "#21252b #e06c75 #98c379 #e5c07b #61afef #c678dd #56b6c2 #abb2bf #767676 #e06c75 #98c379 #e5c07b #61afef #c678dd #56b6c2 #abb2bf"),
  scheme("monokai-pro", "Monokai Pro", "#2d2a2e", "#fcfcfa", "#c1c0c0",
    "#2d2a2e #ff6188 #a9dc76 #ffd866 #fc9867 #ab9df2 #78dce8 #fcfcfa #727072 #ff6188 #a9dc76 #ffd866 #fc9867 #ab9df2 #78dce8 #fcfcfa"),
  scheme("gruvbox-dark", "Gruvbox Dark", "#282828", "#ebdbb2", "#ebdbb2",
    "#282828 #cc241d #98971a #d79921 #458588 #b16286 #689d6a #a89984 #928374 #fb4934 #b8bb26 #fabd2f #83a598 #d3869b #8ec07c #ebdbb2"),
  scheme("gruvbox-light", "Gruvbox Light", "#fbf1c7", "#3c3836", "#3c3836",
    "#fbf1c7 #cc241d #98971a #d79921 #458588 #b16286 #689d6a #7c6f64 #928374 #9d0006 #79740e #b57614 #076678 #8f3f71 #427b58 #3c3836"),
  scheme("rose-pine", "Rosé Pine", "#191724", "#e0def4", "#e0def4",
    "#26233a #eb6f92 #31748f #f6c177 #9ccfd8 #c4a7e7 #ebbcba #e0def4 #6e6a86 #eb6f92 #31748f #f6c177 #9ccfd8 #c4a7e7 #ebbcba #e0def4"),
  scheme("rose-pine-dawn", "Rosé Pine Dawn", "#faf4ed", "#575279", "#575279",
    "#f2e9e1 #b4637a #286983 #ea9d34 #56949f #907aa9 #d7827e #575279 #9893a5 #b4637a #286983 #ea9d34 #56949f #907aa9 #d7827e #575279"),
  scheme("solarized-dark", "Solarized Dark", "#002b36", "#839496", "#839496",
    "#073642 #dc322f #859900 #b58900 #268bd2 #d33682 #2aa198 #eee8d5 #335e69 #cb4b16 #586e75 #657b83 #839496 #6c71c4 #93a1a1 #fdf6e3"),
  scheme("solarized-light", "Solarized Light", "#fdf6e3", "#657b83", "#657b83",
    "#073642 #dc322f #859900 #b58900 #268bd2 #d33682 #2aa198 #bbb5a2 #002b36 #cb4b16 #586e75 #657b83 #839496 #6c71c4 #93a1a1 #fdf6e3"),
];

export const isLight = (background: string) => parseInt(background.slice(3, 5), 16) > 128;

export const find = (id: string) => schemes.find((s) => s.id === id);

/**
 * The terminal's colours. They stay the same whatever the app looks like, unless
 * "auto" ties them to the app's scheme.
 */
export const palette = (id: string, app: Scheme): ITheme => (id === "auto" ? app : (find(id) ?? schemes[0])).theme;
