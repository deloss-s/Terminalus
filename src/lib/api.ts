import { Channel, invoke } from "@tauri-apps/api/core";
import { explainBlocked, localNetwork } from "./network.ts";

export type Host = {
  id: string;
  label: string;
  address: string;
  port: number;
  username: string;
  group: string;
  keyId: string | null;
  hasPassword: boolean;
};

export type HostInput = Omit<Host, "id" | "hasPassword"> & {
  id: string | null;
  /** null keeps the saved password, "" removes it. */
  password: string | null;
};

export type Key = {
  id: string;
  name: string;
  kind: string;
  fingerprint: string;
  public: string;
  created: number;
};

export type Known = { address: string; port: number; algorithm: string; fingerprint: string };

/** The server this device syncs through; `last` is in milliseconds. */
export type SyncInfo = { hostId: string; last: number };
export type SyncSetup = { hostId: string; password: string; mode: "join" | "create" | "replace" };

export type HostKeyEvent = {
  type: "hostKey";
  address: string;
  port: number;
  algorithm: string;
  fingerprint: string;
  previous: string | null;
};
export type AskEvent = {
  type: "ask";
  title: string;
  note: string;
  fields: { label: string; secret: boolean }[];
  canSave: boolean;
};
export type Question = HostKeyEvent | AskEvent;
export type SessionEvent =
  | { type: "status"; text: string }
  | Question
  | { type: "ready" }
  | { type: "closed"; error: string | null; exitCode: number | null };

export type SyncEvent = SessionEvent | { type: "synced"; outcome: "done" | "missing" | "wrongPassword"; changed: boolean };

export type Entry = {
  name: string;
  dir: boolean;
  link: boolean;
  size: number;
  modified: number | null;
  permissions: string;
};
/** A file on this device: a path, or a content URI on Android. */
export type LocalFile = { source: string; name: string };
export type Progress = { done: number; total: number | null };

export type Theme = "auto" | "light" | "dark";
export type Settings = {
  theme: Theme;
  /** The app's scheme when it is light and when it is dark; ids from palette.ts. */
  lightTheme: string;
  darkTheme: string;
  /** Null and empty strings mean the default. */
  fontSize: number | null;
  terminalTheme: string;
  font: string;
  /** Folded host groups; "" is the hosts without a group. */
  collapsed: string[];
  /** The order the user dragged groups and hosts (ids) into, see order.ts. */
  groups: string[];
  order: string[];
  hostRows: boolean;
  showHidden: boolean;
};

export type Reply = { accept: boolean; values?: string[]; save?: boolean };

const channel = <T>(handler: (value: T) => void) => {
  const c = new Channel<T>();
  c.onmessage = handler;
  return c;
};

/** Starts a command that connects to a server. `quiet`: asks for no permission. */
const dial = async (command: string, args: Record<string, unknown>, onEvent: (e: SessionEvent) => void, quiet = false) => {
  if (!quiet) await localNetwork();
  return invoke<string>(command, { ...args, events: channel<SessionEvent>((e) => onEvent(explainBlocked(e))) });
};

export const api = {
  loadSettings: () => invoke<{ settings: Settings; folder: string }>("load_settings"),
  saveSettings: (settings: Settings) => invoke("save_settings", { settings }),
  snapshot: () => invoke<{ hosts: Host[]; keys: Key[]; known: Known[]; sync: SyncInfo | null }>("snapshot"),
  saveHost: (host: HostInput) => invoke<string>("save_host", { host }),
  deleteHost: (id: string) => invoke("delete_host", { id }),
  forgetKnown: (address: string, port: number) => invoke("forget_known", { address, port }),
  generateKey: (name: string, kind: string, comment: string) =>
    invoke<string>("generate_key", { name, kind, comment }),
  importKey: (name: string, text: string, passphrase: string) =>
    invoke<string>("import_key", { name, text, passphrase }),
  updateKey: (id: string, name: string, comment: string) => invoke("update_key", { id, name, comment }),
  deleteKey: (id: string) => invoke("delete_key", { id }),
  exportKey: (id: string, passphrase: string) => invoke<string>("export_key", { id, passphrase }),
  exportKeyFile: (id: string, passphrase: string) => invoke<string>("export_key_file", { id, passphrase }),
  connect: (
    hostId: string,
    cols: number,
    rows: number,
    onEvent: (e: SessionEvent) => void,
    onData: (d: Uint8Array) => void,
  ) =>
    dial(
      "connect",
      { hostId, cols, rows, data: channel<ArrayBuffer | number[]>((d) => onData(new Uint8Array(d))) },
      onEvent,
    ),
  installKey: (hostId: string, keyId: string, onEvent: (e: SessionEvent) => void) =>
    dial("install_key", { hostId, keyId }, onEvent),
  openFiles: (hostId: string, onEvent: (e: SessionEvent) => void) =>
    dial("open_files", { hostId }, onEvent),
  sync: (quiet: boolean, setup: SyncSetup | null, onEvent: (e: SyncEvent) => void) =>
    dial("sync_run", { quiet, setup }, onEvent, quiet),
  syncOff: () => invoke("sync_off"),
  /** Resolves to false when the user closed the save dialog. */
  exportData: (password: string, name: string) => invoke<boolean>("export_data", { password, name }),
  importData: (source: string, password: string) => invoke<{ hosts: number; keys: number }>("import_data", { source, password }),
  list: (id: string, path: string) => invoke<{ path: string; entries: Entry[] }>("sftp_list", { id, path }),
  mkdir: (id: string, dir: string, name: string) => invoke("sftp_mkdir", { id, dir, name }),
  rename: (id: string, dir: string, from: string, to: string) => invoke("sftp_rename", { id, dir, from, to }),
  remove: (id: string, dir: string, name: string) => invoke("sftp_remove", { id, dir, name }),
  pickFiles: () => invoke<LocalFile[]>("pick_files"),
  describeFiles: (sources: string[]) => invoke<LocalFile[]>("describe_files", { sources }),
  upload: (
    args: { id: string; transfer: string; source: string; dir: string; name: string; overwrite: boolean },
    onProgress: (p: Progress) => void,
  ) => invoke("sftp_upload", { ...args, progress: channel(onProgress) }),
  /** Resolves to false when the user closed the save dialog. */
  download: (
    args: { id: string; transfer: string; dir: string; name: string },
    onProgress: (p: Progress) => void,
  ) => invoke<boolean>("sftp_download", { ...args, progress: channel(onProgress) }),
  cancelTransfer: (transfer: string) => invoke("sftp_cancel", { transfer }),
  write: (id: string, data: string) => invoke("session_write", { id, data }),
  resize: (id: string, cols: number, rows: number) => invoke("session_resize", { id, cols, rows }),
  ack: (id: string, bytes: number) => invoke("session_ack", { id, bytes }),
  reply: (id: string, reply: Reply) => invoke("session_reply", { id, reply }),
  close: (id: string) => invoke("session_close", { id }),
};
