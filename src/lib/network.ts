import type { SessionEvent } from "./api.ts";

let asking: Promise<void> | null = null;

/** Android 17 keeps apps off the local network until the user allows it. */
export function localNetwork(): Promise<void> {
  const android = window.TerminalusAndroid;
  if (!android || android.hasLocalNetwork()) return Promise.resolve();
  asking ??= new Promise<void>((done) => {
    window.addEventListener("localnetwork", () => done(), { once: true });
    android.requestLocalNetwork();
  }).finally(() => (asking = null));
  return asking;
}

/** A blocked connection looks like a dead server: says what to check. */
export function explainBlocked(e: SessionEvent): SessionEvent {
  if (e.type !== "closed" || !e.error || window.TerminalusAndroid?.hasLocalNetwork() !== false) return e;
  if (!/not responding|unreachable|Could not connect/.test(e.error)) return e;
  const hint = "If the server is on your local network, allow local network access for Terminalus in Android settings.";
  return { ...e, error: `${e.error}. ${hint}` };
}
