import { api, type Host, type Key, type Known, type Settings, type SyncInfo } from "./api.ts";
import type { Target } from "./address.ts";
import { fontFamily } from "./fonts.ts";
import { moved, sortGroups, sortHosts } from "./order.ts";
import { find, isLight, palette } from "./palette.ts";
import { beside, ids, without, type Pane, type Side, type Split } from "./split.ts";
import { tokens } from "./theme.ts";

export type TabKind = "terminal" | "files";
export type Tab = { id: number; kind: TabKind; host: Host; state: "connecting" | "open" | "closed" };
export type View = "hosts" | "keys" | "settings" | "terminal";

declare global {
  interface Window {
    /** Added by MainActivity: keeps sessions alive while the app is in the background. */
    TerminalusAndroid?: {
      setSessions(count: number): void;
      /** The page's theme changed: recolours the system bars, "#rrggbb". */
      setBars(color: string, dark: boolean): void;
      isSystemDark(): boolean;
      hasLocalNetwork(): boolean;
      /** Answered with a "localnetwork" event. */
      requestLocalNetwork(): void;
    };
  }
}

/** Stands for this device in a tab: the backend starts a local shell for it. */
export const LOCAL: Host = { id: "local", label: "Local", address: "", port: 0, username: "", group: "", keyId: null, hasPassword: false };
export const isLocal = (host: Host) => host.id === LOCAL.id;

export const isAndroid = /Android/.test(navigator.userAgent);
export const isMac = /Macintosh/.test(navigator.userAgent);

const GROUP_COLORS = ["#2fd3e3", "#ff86cb", "#b48cff", "#f3c969", "#5aa9ff", "#ff9a85", "#e58cff"];

const scheme = matchMedia("(prefers-color-scheme: dark)");
const systemDark = () => window.TerminalusAndroid?.isSystemDark() ?? scheme.matches;

class AppState {
  hosts = $state<Host[]>([]);
  keys = $state<Key[]>([]);
  known = $state<Known[]>([]);
  sync = $state<SyncInfo | null>(null);
  loaded = $state(false);
  fatal = $state("");
  toast = $state("");
  view = $state<View>("hosts");
  tabs = $state<Tab[]>([]);
  active = $state(0);
  splits = $state<Split[]>([]);
  /** What the terminal view shows: the active tab and whatever it is split with. */
  pane = $derived<Pane>(this.splitOf(this.active) ?? this.active);
  settings = $state<Settings>({
    theme: "auto", lightTheme: "", darkTheme: "", fontSize: null, terminalTheme: "", font: "", collapsed: [], groups: [], order: [], hostRows: false, showHidden: false,
  });
  /** Groups and hosts as the user arranged them; "" is the hosts without a group. */
  groups = $derived(sortGroups(this.hosts.map((h) => h.group), this.settings.groups));
  sorted = $derived(sortHosts(this.hosts, this.groups, this.settings.order));
  // By name, so that a group keeps its colour when it is moved.
  #named = $derived(this.groups.filter(Boolean).sort((a, b) => a.localeCompare(b)));
  groupColor = (name: string) => (name ? GROUP_COLORS[this.#named.indexOf(name) % GROUP_COLORS.length] : "#a19fc4");
  /** Where everything is stored. */
  folder = $state("");
  #systemDark = $state(systemDark());
  dark = $derived(this.settings.theme === "auto" ? this.#systemDark : this.settings.theme === "dark");
  scheme = $derived.by(() => {
    const chosen = find(this.dark ? this.settings.darkTheme : this.settings.lightTheme);
    if (chosen && isLight(chosen.theme.background!) !== this.dark) return chosen;
    return find(this.dark ? "terminalus-dark" : "terminalus-light")!;
  });
  /** Null for the app's own schemes: app.css has their colours. */
  tokens = $derived(this.scheme.id.startsWith("terminalus") ? null : tokens(this.scheme));
  palette = $derived(palette(this.settings.terminalTheme, this.scheme));
  fontFamily = $derived(fontFamily(this.settings.font));
  fontSize = $derived(this.settings.fontSize ?? (isAndroid ? 13 : 14));

  #nextTab = 1;
  #toastTimer = 0;

  constructor() {
    const update = () => (this.#systemDark = systemDark());
    scheme.addEventListener("change", update);
    window.addEventListener("systemtheme", update); // sent by MainActivity
  }

  async loadSettings() {
    try {
      const { settings, folder } = await api.loadSettings();
      [this.settings, this.folder] = [settings, folder];
    } catch (e) {
      this.say(String(e));
    }
  }

  set(change: Partial<Settings>) {
    Object.assign(this.settings, change);
    api.saveSettings($state.snapshot(this.settings)).catch((e) => this.say(String(e)));
  }

  async refresh() {
    try {
      const s = await api.snapshot();
      [this.hosts, this.keys, this.known, this.sync] = [s.hosts, s.keys, s.known, s.sync];
      this.loaded = true;
    } catch (e) {
      this.fatal = String(e);
    }
  }

  /** After a sync: takes the order from other devices, and tells open tabs if their host got another id. */
  async loadOrder() {
    const { settings } = await api.loadSettings();
    [this.settings.groups, this.settings.order] = [settings.groups, settings.order];
    for (const { host } of this.tabs) {
      if (this.hosts.some((h) => h.id === host.id)) continue;
      const same = this.hosts.find((h) => h.address === host.address && h.port === host.port && h.username === host.username);
      if (same) host.id = same.id;
    }
  }

  moveGroup(name: string, target: string, after: boolean) {
    const groups = moved(this.groups, name, target, after);
    // Left out, "no group" stays last when new groups appear.
    if (groups.at(-1) === "") groups.pop();
    this.set({ groups });
  }

  /** Puts a host into a group: next to another host, or at the end. */
  async moveHost(host: Host, group: string, target?: Host, after = true) {
    if (target?.id === host.id) return;
    target ??= this.sorted.findLast((h) => h.group === group && h.id !== host.id);
    const ids = this.sorted.map((h) => h.id);
    const order = target ? moved(ids, host.id, target.id, after) : ids;
    const old = host.group;
    if (old !== group) {
      host.group = group;
      const { hasPassword, ...rest } = $state.snapshot(host);
      try {
        await api.saveHost({ ...rest, password: null });
      } catch (e) {
        host.group = old;
        return this.say(String(e));
      }
    }
    this.set({ order });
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
    return id;
  }

  /** Connects to a typed address, reusing the saved host when there is one. */
  async connectTo(target: Target, kind: TabKind = "terminal") {
    const same = (h: Host) => h.address === target.address && h.port === target.port && h.username === target.username;
    let host = this.hosts.find(same);
    if (!host) {
      try {
        const id = await api.saveHost({ id: null, label: "", group: "", keyId: null, password: null, ...target });
        await this.refresh();
        host = this.hosts.find((h) => h.id === id);
      } catch (e) {
        this.say(String(e));
      }
    }
    if (host) this.connect(host, kind);
  }

  /** The local terminal opened last, or a new one. */
  local() {
    const open = this.tabs.findLast((t) => isLocal(t.host) && t.kind === "terminal");
    if (open) this.show(open.id);
    else this.connect(LOCAL);
  }

  show(id: number) {
    this.active = id;
    this.view = "terminal";
  }

  splitOf(id: number): Split | undefined {
    return this.splits.find((s) => ids(s).includes(id));
  }

  /** Takes a tab out of its split; it keeps running on its own. */
  detach(id: number) {
    const i = this.splits.findIndex((s) => ids(s).includes(id));
    if (i < 0) return;
    const rest = without(this.splits[i], id);
    if (rest === null || typeof rest === "number") this.splits.splice(i, 1);
    else this.splits[i] = rest;
  }

  /** Gives a tab the whole screen again; in the bar it goes after its former partners. */
  unsplit(id: number) {
    const partners = ids(this.splitOf(id) ?? id).filter((n) => n !== id);
    this.detach(id);
    const tab = this.tabs.find((t) => t.id === id)!;
    const rest = this.tabs.filter((t) => t !== tab);
    const last = rest.findLastIndex((t) => partners.includes(t.id));
    if (last >= 0) this.tabs = rest.toSpliced(last + 1, 0, tab);
    this.show(id);
  }

  /** Shows a tab next to another one. */
  split(id: number, target: number, side: Side) {
    if (id === target) return;
    this.detach(id);
    const i = this.splits.findIndex((s) => ids(s).includes(target));
    const made = beside(this.splits[i] ?? target, target, id, side) as Split;
    if (i < 0) this.splits.push(made);
    else this.splits[i] = made;
    // Neighbours on the screen are neighbours in the tab bar.
    const order = ids(made);
    const first = this.tabs.findIndex((t) => order.includes(t.id));
    const rest = this.tabs.filter((t) => !order.includes(t.id));
    this.tabs = rest.toSpliced(first, 0, ...order.map((n) => this.tabs.find((t) => t.id === n)!));
    this.show(id);
  }

  closeTab(id: number) {
    const i = this.tabs.findIndex((t) => t.id === id);
    if (i < 0) return;
    const partners = ids(this.splitOf(id) ?? id).filter((n) => n !== id);
    this.detach(id);
    this.tabs.splice(i, 1);
    if (this.active !== id) return;
    const next = this.tabs.find((t) => t.id === partners[0]) ?? this.tabs[Math.min(i, this.tabs.length - 1)];
    if (next) this.active = next.id;
    else if (this.view === "terminal") this.view = "hosts";
  }

  zoom(step: number) {
    this.set({ fontSize: Math.min(28, Math.max(8, this.fontSize + step)) });
  }
}

export const app = new AppState();
