import { api, type Host, type Key, type Known } from "./api.ts";

export type TabKind = "terminal" | "files";
export type Tab = { id: number; kind: TabKind; host: Host; state: "connecting" | "open" | "closed" };
export type View = "hosts" | "keys" | "known" | "terminal";

declare global {
  interface Window {
    /** Added by MainActivity: keeps sessions alive while the app is in the background. */
    TerminalusAndroid?: { setSessions(count: number): void };
  }
}

export const isAndroid = /Android/.test(navigator.userAgent);
export const isMac = /Macintosh/.test(navigator.userAgent);

class AppState {
  hosts = $state<Host[]>([]);
  keys = $state<Key[]>([]);
  known = $state<Known[]>([]);
  loaded = $state(false);
  fatal = $state("");
  toast = $state("");
  view = $state<View>("hosts");
  tabs = $state<Tab[]>([]);
  active = $state(0);
  fontSize = $state(Number(localStorage.getItem("fontSize")) || (isAndroid ? 13 : 14));

  #nextTab = 1;
  #toastTimer = 0;

  async refresh() {
    try {
      const s = await api.snapshot();
      [this.hosts, this.keys, this.known] = [s.hosts, s.keys, s.known];
      this.loaded = true;
    } catch (e) {
      this.fatal = String(e);
    }
  }

  say(text: string) {
    this.toast = text;
    clearTimeout(this.#toastTimer);
    this.#toastTimer = window.setTimeout(() => (this.toast = ""), 3500);
  }

  connect(host: Host, kind: TabKind = "terminal") {
    const id = this.#nextTab++;
    this.tabs.push({ id, kind, host: { ...host }, state: "connecting" });
    this.show(id);
  }

  show(id: number) {
    this.active = id;
    this.view = "terminal";
  }

  closeTab(id: number) {
    const i = this.tabs.findIndex((t) => t.id === id);
    if (i < 0) return;
    this.tabs.splice(i, 1);
    if (this.active !== id) return;
    const next = this.tabs[Math.min(i, this.tabs.length - 1)];
    if (next) this.active = next.id;
    else if (this.view === "terminal") this.view = "hosts";
  }

  zoom(step: number) {
    this.fontSize = Math.min(28, Math.max(8, this.fontSize + step));
    localStorage.setItem("fontSize", String(this.fontSize));
  }
}

export const app = new AppState();
