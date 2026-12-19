import { readText, writeText } from "@tauri-apps/plugin-clipboard-manager";
import { app } from "./state.svelte.ts";

export async function copy(text: string, done = "Скопировано") {
  try {
    await writeText(text);
    app.say(done);
  } catch (e) {
    app.say(`Не удалось скопировать: ${e}`);
  }
}

/** Empty string when the clipboard holds no text. */
export const paste = () => readText().catch(() => "");
