import { readText, writeText } from "@tauri-apps/plugin-clipboard-manager";
import { app } from "./state.svelte.ts";

export async function copy(text: string, done = "Copied") {
  try {
    await writeText(text);
    app.say(done);
  } catch (e) {
    app.say(`Could not copy: ${e}`);
  }
}

/** Empty string when the clipboard holds no text. */
export const paste = () => readText().catch(() => "");
