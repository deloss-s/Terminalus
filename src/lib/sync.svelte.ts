/** When to sync, and what came of it. The work itself is in sync.rs. */
import { listen } from "@tauri-apps/api/event";
import { api, type Question, type SyncSetup } from "./api.ts";
import { app } from "./state.svelte.ts";

const AFTER_CHANGE = 3000;
const INTERVAL = 5 * 60_000;
const DAY = 24 * 3600_000;

export type SyncResult = "done" | "missing" | "wrongPassword" | "failed";

class SyncState {
  running = $state(false);
  progress = $state("");
  error = $state("");
  question = $state<Question | null>(null);
  #now = $state(Date.now());
  /** Failing for so long that the user should look; a day offline is normal. */
  stale = $derived(!!app.sync && !!this.error && this.#now - app.sync.last > DAY);

  #job = "";
  #timer = 0;
  #pending = false;

  start() {
    void listen("vault-changed", () => {
      this.#pending = true;
      clearTimeout(this.#timer);
      this.#timer = window.setTimeout(() => this.auto(), AFTER_CHANGE);
    });
    setInterval(() => document.hidden || this.auto(), INTERVAL);
    window.addEventListener("online", () => this.auto());
    document.addEventListener("visibilitychange", () => {
      // Leaving: send what is waiting, the system may stop the app. Coming
      // back: fetch, unless that was just done.
      if (document.hidden ? this.#pending : Date.now() - (app.sync?.last ?? 0) > 30_000) this.auto();
    });
    this.auto();
  }

  /** In the background: asks nothing, and tells only the Settings page. */
  auto() {
    if (app.sync && !this.running) void this.run(true);
  }

  async run(quiet: boolean, setup: SyncSetup | null = null): Promise<SyncResult> {
    if (this.running) return "failed";
    clearTimeout(this.#timer);
    this.#pending = false;
    this.running = true;
    this.progress = "Connecting";
    let result = "failed" as SyncResult;
    let changed = false;
    let error = "";
    try {
      let close!: () => void;
      const closed = new Promise<void>((done) => (close = done));
      this.#job = await api.sync(quiet, setup, (e) => {
        if (e.type === "status") this.progress = e.text;
        else if (e.type === "synced") [result, changed] = [e.outcome, e.changed];
        else if (e.type === "closed") {
          error = e.error ?? "";
          close();
        } else if (e.type !== "ready") this.question = e;
      });
      await closed;
      void api.close(this.#job);
    } catch (e) {
      error = String(e);
    }
    this.#job = "";
    this.question = null;
    this.error = error;
    this.#now = Date.now();
    // The host's password or the server's key may have been saved as well.
    if (!quiet || changed) await app.refresh();
    else if (result === "done" && app.sync) app.sync.last = this.#now;
    if (changed) await app.loadOrder();
    this.running = false;
    // Something was changed here in the meantime.
    if (this.#pending && result === "done") this.auto();
    return result;
  }

  reply(accept: boolean, values?: string[], save?: boolean) {
    this.question = null;
    void api.reply(this.#job, { accept, values, save });
  }

  async off() {
    await api.syncOff();
    this.error = "";
    await app.refresh();
  }
}

export const sync = new SyncState();
