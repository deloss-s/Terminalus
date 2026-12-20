/** Bundled terminal fonts, see src/fonts. The first one is the default. */
export const fonts = [
  { id: "jetbrains", name: "JetBrains Mono", family: "JetBrainsMono Nerd Font" },
  { id: "firacode", name: "Fira Code", family: "FiraCode Nerd Font" },
  { id: "hack", name: "Hack", family: "Hack Nerd Font" },
  { id: "meslo", name: "Meslo LG S", family: "MesloLGS Nerd Font" },
  { id: "caskaydia", name: "Caskaydia Cove (Cascadia Code)", family: "CaskaydiaCove Nerd Font" },
  { id: "saucecode", name: "Sauce Code Pro (Source Code Pro)", family: "SauceCodePro Nerd Font" },
];

export const fontFamily = (id: string) => (fonts.find((f) => f.id === id) ?? fonts[0]).family;

/** The terminal measures letters once, so the font has to be there first. */
export const loadFont = (family: string) =>
  Promise.all([400, 700].map((weight) => document.fonts.load(`${weight} 14px "${family}"`))).catch(() => {});
