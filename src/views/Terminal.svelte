<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { Terminal } from "@xterm/xterm";
  import { FitAddon } from "@xterm/addon-fit";
  import Icon from "../lib/Icon.svelte";
  import Cover from "../lib/Cover.svelte";
  import { api, type Question as Q } from "../lib/api.ts";
  import { app, isMac, type Tab } from "../lib/state.svelte.ts";
  import { copy, paste } from "../lib/clipboard.ts";
  import { diffInput, keySequence, withMods, type Mods } from "../lib/input.ts";

  let { tab, visible }: { tab: Tab; visible: boolean } = $props();

  const touch = matchMedia("(pointer: coarse)").matches;
  let box: HTMLDivElement;
  let field = $state<HTMLTextAreaElement>();
  let status = $state("");
  let error = $state("");
  let question = $state<Q | null>(null);
  let selecting = $state(false);
  let mods = $state<Mods>({});
  let session = "";
  let alive = true;
  let attempt = 0;

  const term = new Terminal({
    fontFamily: '"JetBrains Mono", monospace',
    fontSize: untrack(() => app.fontSize),
    cursorBlink: true,
    scrollback: 10000,
    macOptionIsMeta: true,
    theme: {
      background: "#0e1113", foreground: "#dfe5e1", cursor: "#ff7a5c", cursorAccent: "#0e1113",
      selectionBackground: "#ff7a5c55",
      black: "#22292d", red: "#f2707c", green: "#6ccb9f", yellow: "#e9bd5b",
      blue: "#62aee6", magenta: "#b794f0", cyan: "#5cc5c9", white: "#cfd6d2",
      brightBlack: "#6d7a7e", brightRed: "#ff919b", brightGreen: "#8fe3bc", brightYellow: "#ffd880",
      brightBlue: "#8cc8f7", brightMagenta: "#cfb3ff", brightCyan: "#84e0e3", brightWhite: "#ffffff",
    },
  });
  const fit = new FitAddon();

  async function connect() {
    const mine = ++attempt;
    if (session) api.close(session);
    session = "";
    [error, question, status] = ["", null, "Подключение"];
    tab.state = "connecting";
    let unacked = 0;
    const current = () => alive && mine === attempt;
    try {
      const id = await api.connect(
        tab.host.id,
        term.cols,
        term.rows,
        (e) => {
          if (!current()) return;
          if (e.type === "status") status = e.text;
          else if (e.type === "ready") {
            status = "";
            tab.state = "open";
            app.refresh(); // a password or host key may have been saved
            focus();
          } else if (e.type === "closed") {
            tab.state = "closed";
            [status, question] = ["", null];
            if (!e.error) app.closeTab(tab.id);
            else error = e.error;
          } else question = e;
        },
        (data) => {
          if (!current()) return;
          term.write(data, () => {
            unacked += data.length;
            if (unacked < 65536) return;
            api.ack(session, unacked);
            unacked = 0;
          });
        },
      );
      if (!current()) return void api.close(id);
      session = id;
      api.resize(id, term.cols, term.rows);
    } catch (e) {
      tab.state = "closed";
      [status, error] = ["", String(e)];
    }
  }

  const send = (data: string) => {
    if (session && tab.state === "open") api.write(session, data);
  };
  const press = (key: string) => {
    term.input(keySequence(key, mods, term.modes.applicationCursorKeysMode) ?? withMods(key, mods));
    mods = {};
  };

  function refit() {
    if (visible && box?.offsetWidth) fit.fit();
  }
  function focus() {
    if (!visible || question) return;
    if (touch) field?.focus();
    else term.focus();
  }

  // --- Touch keyboard: our own field, see lib/input.ts ---
  // The padding gives Backspace something to delete.
  const PAD = "\u00a0".repeat(16);
  let typed = PAD;
  function reset() {
    typed = PAD;
    if (field) {
      field.value = PAD;
      field.setSelectionRange(PAD.length, PAD.length);
    }
  }
  function oninput(e: Event) {
    const { erase, text } = diffInput(typed, field!.value);
    typed = field!.value;
    const out = text.replace(/\u00a0/g, " ").replace(/\n/g, "\r");
    const modified = mods.ctrl || mods.alt;
    term.input("\x7f".repeat(erase) + (modified ? withMods(out, mods) : out));
    mods = {};
    const composing = (e as InputEvent).isComposing;
    if (out.includes("\r") || modified || typed.length < 4 || (!composing && typed.length > 200)) reset();
  }
  function onkeydown(e: KeyboardEvent) {
    // 229 is the on-screen keyboard: its text arrives through `input`.
    if (e.keyCode === 229 || e.isComposing) return;
    const m = { ctrl: e.ctrlKey || mods.ctrl, alt: e.altKey || mods.alt, shift: e.shiftKey };
    if (e.ctrlKey && e.shiftKey && clipboardKey(e)) return;
    const seq = keySequence(e.key, m, term.modes.applicationCursorKeysMode);
    const out = seq ?? (e.key.length === 1 && (m.ctrl || m.alt) ? withMods(e.key, m) : null);
    if (out === null) return;
    e.preventDefault();
    term.input(out);
    mods = {};
    reset();
  }

  function clipboardKey(e: KeyboardEvent): boolean {
    if (e.code === "KeyC" && term.hasSelection()) copySelection();
    else if (e.code === "KeyV") pasteText();
    else return false;
    e.preventDefault();
    return true;
  }
  async function pasteText() {
    const text = await paste();
    if (text) term.paste(text);
    focus();
  }
  function copySelection() {
    copy(term.getSelection());
    term.clearSelection();
    focus();
  }

  // --- Touch gestures: drag scrolls, long press selects, two fingers zoom ---
  let hold = 0;
  let lastY = 0;
  let moved = false;
  let anchor: number | null = null;
  let pinch = 0;

  const rowHeight = () => box.querySelector(".xterm-screen")!.clientHeight / term.rows;
  function cellAt(t: Touch): number {
    const r = box.querySelector(".xterm-screen")!.getBoundingClientRect();
    const clamp = (v: number, max: number) => Math.min(max - 1, Math.max(0, Math.floor(v)));
    const col = clamp(((t.clientX - r.left) / r.width) * term.cols, term.cols);
    const row = clamp(((t.clientY - r.top) / r.height) * term.rows, term.rows);
    return (row + term.buffer.active.viewportY) * term.cols + col;
  }
  function select(from: number, to: number) {
    const start = Math.min(from, to);
    term.select(start % term.cols, Math.floor(start / term.cols), Math.abs(to - from) + 1);
  }
  function selectWord(cell: number) {
    const row = Math.floor(cell / term.cols);
    const line = term.buffer.active.getLine(row)?.translateToString(false) ?? "";
    let a = cell % term.cols;
    let b = a;
    if (/\S/.test(line[a] ?? " ")) {
      while (a > 0 && /\S/.test(line[a - 1])) a--;
      while (b < line.length - 1 && /\S/.test(line[b + 1])) b++;
    }
    select(row * term.cols + a, row * term.cols + b);
  }
  const spread = (e: TouchEvent) =>
    Math.hypot(e.touches[0].clientX - e.touches[1].clientX, e.touches[0].clientY - e.touches[1].clientY);

  function touchstart(e: TouchEvent) {
    // Otherwise the system's own long press steals the gesture and the focus.
    e.preventDefault();
    e.stopPropagation();
    clearTimeout(hold);
    if (e.touches.length === 2) {
      pinch = spread(e);
      moved = true;
      return;
    }
    const t = e.touches[0];
    [lastY, moved, anchor] = [t.clientY, false, null];
    hold = window.setTimeout(() => {
      anchor = cellAt(t);
      selectWord(anchor);
      navigator.vibrate?.(15);
    }, 450);
  }
  function touchmove(e: TouchEvent) {
    e.preventDefault();
    e.stopPropagation();
    if (e.touches.length === 2) {
      const ratio = spread(e) / pinch;
      if (ratio > 1.12 || ratio < 0.89) {
        app.zoom(ratio > 1 ? 1 : -1);
        pinch = spread(e);
      }
      return;
    }
    const t = e.touches[0];
    if (anchor !== null) return select(anchor, cellAt(t));
    const lines = Math.trunc((lastY - t.clientY) / rowHeight());
    if (Math.abs(lastY - t.clientY) > 8) {
      moved = true;
      clearTimeout(hold);
    }
    if (!lines) return;
    lastY -= lines * rowHeight();
    if (term.modes.mouseTrackingMode !== "none") {
      const { clientX, clientY } = t;
      const target = box.querySelector(".xterm-screen")!;
      for (let i = 0; i < Math.abs(lines); i++)
        target.dispatchEvent(new WheelEvent("wheel", { deltaY: Math.sign(lines) * 40, clientX, clientY, bubbles: true, cancelable: true }));
    } else if (term.buffer.active.type === "alternate") {
      const key = lines > 0 ? "ArrowDown" : "ArrowUp";
      send(keySequence(key, {}, term.modes.applicationCursorKeysMode)!.repeat(Math.abs(lines)));
    } else term.scrollLines(lines);
  }
  function touchend(e: TouchEvent) {
    e.preventDefault();
    e.stopPropagation();
    clearTimeout(hold);
    if (moved || anchor !== null || e.touches.length) return;
    if (term.hasSelection()) term.clearSelection();
    else focus();
  }

  onMount(() => {
    term.loadAddon(fit);
    term.open(box);
    term.onData(send);
    term.onBinary(send);
    term.onResize(({ cols, rows }) => session && api.resize(session, cols, rows));
    term.onSelectionChange(() => (selecting = term.hasSelection()));
    if (touch) {
      term.textarea!.disabled = true;
      reset();
      const o = { passive: false, capture: true };
      box.addEventListener("touchstart", touchstart, o);
      box.addEventListener("touchmove", touchmove, o);
      box.addEventListener("touchend", touchend, o);
    }
    term.attachCustomKeyEventHandler((e) => {
      if (e.type !== "keydown") return true;
      const command = isMac ? e.metaKey : e.ctrlKey;
      if (command && ["Equal", "Minus"].includes(e.code)) {
        e.preventDefault();
        app.zoom(e.code === "Equal" ? 1 : -1);
        return false;
      }
      // macOS copies and pastes through the Edit menu.
      if (isMac || !e.ctrlKey) return true;
      const wants = e.shiftKey || e.code === "KeyV" || (e.code === "KeyC" && term.hasSelection());
      return !(wants && clipboardKey(e));
    });
    const observer = new ResizeObserver(refit);
    observer.observe(box);
    // Measure with the real font, not the fallback.
    document.fonts.load(`${app.fontSize}px "JetBrains Mono"`).finally(() => {
      if (!alive) return;
      refit();
      connect();
    });
    return () => {
      alive = false;
      observer.disconnect();
      if (session) api.close(session);
      term.dispose();
    };
  });

  $effect(() => {
    term.options.fontSize = app.fontSize;
    refit();
  });
  $effect(() => {
    if (visible)
      requestAnimationFrame(() => {
        refit();
        untrack(focus);
      });
  });

  const extra: [string, string][] = [
    ["Esc", "Escape"], ["Tab", "Tab"], ["←", "ArrowLeft"], ["↓", "ArrowDown"], ["↑", "ArrowUp"], ["→", "ArrowRight"],
    ["|", "|"], ["/", "/"], ["-", "-"], ["~", "~"], ["Home", "Home"], ["End", "End"], ["PgUp", "PageUp"], ["PgDn", "PageDown"],
  ];
  // Keeps the on-screen keyboard open when a button is tapped.
  const keep = (e: Event) => e.preventDefault();
</script>

<div class="wrap" class:hidden={!visible}>
  <div class="screen">
    <div class="box" bind:this={box}></div>
    {#if touch}
      <textarea bind:this={field} class="hidden-field" aria-label="Ввод в терминал" autocapitalize="off" autocomplete="off" spellcheck="false"
        {oninput} {onkeydown} onblur={reset}></textarea>
      {#if selecting}
        <div class="bubble row">
          <button class="btn primary" onmousedown={keep} onclick={copySelection}>Копировать</button>
          <button class="btn" onmousedown={keep} onclick={() => term.clearSelection()}>Снять</button>
        </div>
      {/if}
    {/if}
    <Cover {tab} {question} {status} {error} onretry={connect} onreply={(r) => { question = null; api.reply(session, r); }} />
  </div>
  {#if touch}
    <div class="extra" role="toolbar" aria-label="Дополнительные клавиши">
      {#each ["ctrl", "alt"] as const as m}
        <button class:on={mods[m]} aria-pressed={!!mods[m]} onmousedown={keep} onclick={() => (mods = { ...mods, [m]: !mods[m] })}>{m === "ctrl" ? "Ctrl" : "Alt"}</button>
      {/each}
      {#each extra as [label, key]}<button onmousedown={keep} onclick={() => press(key)}>{label}</button>{/each}
      <button aria-label="Вставить" onmousedown={keep} onclick={pasteText}><Icon name="paste" size={18} /></button>
    </div>
  {/if}
</div>

<style>
  .wrap { position: absolute; inset: 0; display: flex; flex-direction: column; background: var(--deep); }
  .hidden { visibility: hidden; pointer-events: none; }
  .screen { position: relative; flex: 1; min-height: 0; }
  .box { position: absolute; inset: 8px 4px 4px 10px; }
  .hidden-field { position: absolute; left: 0; bottom: 0; width: 1px; min-height: 1px; height: 1px; padding: 0; border: 0; opacity: 0; resize: none; }
  .bubble { position: absolute; right: 12px; top: 12px; z-index: 4; }
  .extra { display: flex; gap: 4px; padding: 6px; overflow-x: auto; background: var(--surface); scrollbar-width: none; flex: none; }
  .extra button { flex: 1 0 auto; min-width: 42px; height: 40px; padding: 0 9px; border-radius: 8px; background: var(--raised); font-size: 14px; display: grid; place-items: center; }
  .extra button.on { background: var(--accent); color: var(--on-accent); }
</style>
