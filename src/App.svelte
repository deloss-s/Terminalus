<script lang="ts">
  import { onMount } from "svelte";
  import { onBackButtonPress } from "@tauri-apps/api/app";
  import Icon from "./lib/Icon.svelte";
  import Picker from "./lib/Picker.svelte";
  import Hosts from "./views/Hosts.svelte";
  import Keys from "./views/Keys.svelte";
  import Settings from "./views/Settings.svelte";
  import Files from "./views/Files.svelte";
  import Terminal from "./views/Terminal.svelte";
  import { app, isAndroid, isLocal, isMac, LOCAL, type View } from "./lib/state.svelte.ts";
  import { sync } from "./lib/sync.svelte.ts";
  import { TOKENS } from "./lib/theme.ts";
  import { dragging } from "./lib/drag.ts";
  import { half, ids, layout, sideAt, type Bar, type Rect, type Side } from "./lib/split.ts";
  import type { Host } from "./lib/api.ts";

  let editing = $state<Host | "new" | null>(null);
  let arranging = $state(false);
  let picking = $state(false);
  let keyPanel = $state<string | null>(null);

  const nav = [
    { view: "terminal", label: "Terminal" },
    { view: "hosts", label: "Hosts" },
    { view: "keys", label: "Keys" },
    { view: "settings", label: "Settings" },
  ] as const;

  onMount(() => void app.refresh().then(() => sync.start()));

  $effect.pre(() => {
    const root = document.documentElement;
    root.dataset.theme = app.dark ? "dark" : "light";
    for (const name of TOKENS) root.style.setProperty(`--${name}`, app.tokens?.[name] ?? null);
    window.TerminalusAndroid?.setBars(getComputedStyle(root).getPropertyValue("--deep").trim(), app.dark);
  });

  /** Where Android's back button leads; null lets the system close the app. */
  const back = $derived.by((): (() => void) | null => {
    if (picking) return () => (picking = false);
    if (app.view === "hosts" && arranging) return () => (arranging = false);
    if (app.view === "hosts") return editing ? () => (editing = null) : null;
    if (app.view === "keys" && keyPanel) return () => (keyPanel = null);
    return () => (app.view = "hosts");
  });
  const canGoBack = $derived(back !== null);
  $effect(() => {
    if (!isAndroid || !canGoBack) return;
    const listener = onBackButtonPress(() => back?.());
    return () => void listener.then((l) => l.unregister());
  });

  const live = $derived(app.tabs.filter((t) => t.state !== "closed").length);
  $effect(() => window.TerminalusAndroid?.setSessions(live));

  const current = $derived(app.view === "terminal" ? app.tabs.find((t) => t.id === app.active) : undefined);

  const go = (view: View) => (app.view = view);
  $effect(() => {
    if (app.view !== "hosts") arranging = false;
  });

  // --- Split screen: a tab is dragged from the bar to an edge of another one ---
  let area: HTMLDivElement;
  let bar: HTMLDivElement;
  let dock = $state<HTMLDivElement>();
  const shown = $derived(layout(app.view === "terminal" ? app.pane : -1));
  // Not in the order of the bar: moving a terminal in the page resets it.
  const mounted = $derived([...app.tabs].sort((a, b) => a.id - b.id));
  const FULL: Rect = { x: 0, y: 0, w: 1, h: 1 };
  const place = ({ x, y, w, h }: Rect) => `left:${x * 100}%;top:${y * 100}%;width:${w * 100}%;height:${h * 100}%`;

  type Held = { id: number; label: string; x: number; y: number; back: { view: View; active: number }; /** The only tab: a second one is opened. */ alone: boolean };
  let held = $state<Held | null>(null);
  let drop = $state<{ target: number; side: Side; zone: Rect } | "bar" | null>(null);

  const drag = dragging({
    start(from, x, y) {
      const id = Number(from.closest<HTMLElement>("[data-tab]")?.dataset.tab);
      const tab = app.tabs.find((t) => t.id === id);
      if (!tab || from.closest(".x")) return false;
      picking = false;
      held = { id, label: tab.host.label, x, y, back: { view: app.view, active: app.active }, alone: app.tabs.length === 1 };
      // There has to be another tab on the screen to put this one next to.
      if (app.view !== "terminal" || app.pane === id) {
        const i = app.tabs.indexOf(tab);
        app.show((app.tabs[i - 1] ?? app.tabs[i + 1] ?? tab).id);
      }
      return true;
    },
    move(x, y) {
      if (!held) return;
      [held.x, held.y] = [x, y];
      drop = null;
      const b = bar.getBoundingClientRect();
      if (y < b.bottom) {
        if (app.splitOf(held.id)) drop = "bar";
        return;
      }
      const r = area.getBoundingClientRect();
      const [px, py] = [(x - r.left) / r.width, (y - r.top) / r.height];
      for (const [target, p] of shown.panes) {
        const [inX, inY] = [(px - p.x) / p.w, (py - p.y) / p.h];
        if (inX < 0 || inX > 1 || inY < 0 || inY > 1 || (target === held.id && !held.alone)) continue;
        const side = sideAt(inX, inY, p.w * r.width, p.h * r.height);
        drop = { target, side, zone: half(p, side) };
      }
    },
    end(dropped) {
      const [h, to] = [held!, drop];
      held = drop = null;
      if (!dropped || !to) [app.view, app.active] = [h.back.view, h.back.active];
      else if (to === "bar") app.unsplit(h.id);
      else {
        const id = h.alone ? app.connect(app.tabs[0].host, app.tabs[0].kind) : h.id;
        app.split(id, to.target, to.side);
      }
    },
  });

  function resize(e: PointerEvent, { split, area: part }: Bar) {
    const handle = e.currentTarget as HTMLElement;
    handle.setPointerCapture(e.pointerId);
    const r = area.getBoundingClientRect();
    const move = (e: PointerEvent) => {
      const at = split.row ? ((e.clientX - r.left) / r.width - part.x) / part.w : ((e.clientY - r.top) / r.height - part.y) / part.h;
      split.at = Math.min(0.85, Math.max(0.15, at));
    };
    const stop = () => {
      handle.removeEventListener("pointermove", move);
      handle.removeEventListener("lostpointercapture", stop);
    };
    handle.addEventListener("pointermove", move);
    handle.addEventListener("lostpointercapture", stop);
  }
  const edge = ({ split: s, area: p }: Bar): string =>
    s.row ? `left:${(p.x + p.w * s.at) * 100}%;top:${p.y * 100}%;height:${p.h * 100}%` : `top:${(p.y + p.h * s.at) * 100}%;left:${p.x * 100}%;width:${p.w * 100}%`;
</script>

<div class="shell" class:terminal={app.view === "terminal"}>
  <div class="tabs" class:mac={isMac} class:into={drop === "bar"} data-tauri-drag-region bind:this={bar} {@attach drag}>
    <button class="bar-btn home" class:on={app.view !== "terminal"} aria-label="Back to hosts" title="Hosts" onclick={() => { picking = false; go("hosts"); }}><Icon name="hosts" size={17} /></button>
    <div class="strip" data-tauri-drag-region>
      {#each app.tabs as tab, i (tab.id)}
        {@const split = app.splitOf(tab.id)}
        {@const on = app.view === "terminal" && app.active === tab.id}
        <div data-tab={tab.id} class={["tab", { on, paired: split, next: split && split === app.splitOf(app.tabs[i + 1]?.id), held: held?.id === tab.id }]} {@attach (node) => { if (on) node.scrollIntoView({ block: "nearest", inline: "nearest" }); }}>
          <button class="title" onclick={() => { picking = false; app.show(tab.id); }}><span class="lamp {tab.state}"></span>{#if tab.kind === "files"}<Icon name="folder" size={14} />{:else if isLocal(tab.host)}<Icon name="terminal" size={14} />{/if}<span class="ellipsis">{tab.host.label}</span></button>
          <button class="x" aria-label="Close {tab.host.label}" onclick={() => app.closeTab(tab.id)}><Icon name="close" size={12} /></button>
        </div>
      {/each}
    </div>
    <button class="bar-btn" class:on={picking} aria-label="New tab" title="New tab" aria-expanded={picking} onclick={() => (picking = !picking)}><Icon name="plus" size={18} /></button>
    {#if current && !isLocal(current.host)}
      {@const other = current.kind === "files" ? "terminal" : "files"}
      <button class="bar-btn far" aria-label={other === "files" ? "Files" : "Terminal"} title={other === "files" ? "Files on this server" : "Terminal on this server"} onclick={() => app.connect(current.host, other)}><Icon name={other === "files" ? "folder" : "terminal"} size={17} /></button>
    {/if}
  </div>
  <div class="body">
    <nav>
      {#each nav as item}
        <button class:on={app.view === item.view && item.view !== "terminal"} class:alert={item.view === "settings" && sync.stale} aria-current={app.view === item.view ? "page" : undefined} title={item.view === "terminal" ? "A shell on this device" : undefined} onclick={() => (item.view === "terminal" ? app.connect(LOCAL) : go(item.view))}>
          <Icon name={item.view} size={22} /><span>{item.label}</span>
        </button>
      {/each}
    </nav>
    <main>
      {#if app.fatal}
        <div class="empty"><h2>The vault did not open</h2><p class="error">{app.fatal}</p><button class="btn" onclick={() => location.reload()}>Try again</button></div>
      {:else if app.view === "hosts"}<Hosts bind:editing bind:arranging />
      {:else if app.view === "keys"}<Keys bind:panel={keyPanel} />
      {:else if app.view === "settings"}<Settings />
      {/if}
      <div class="area" class:off={app.view !== "terminal"} bind:this={area}>
        {#each mounted as tab (tab.id)}
          {@const rect = shown.panes.get(tab.id)}
          {@const active = !!rect && app.active === tab.id}
          <div class="pane" class:active={active && shown.panes.size > 1} class:off={!rect} style={place(rect ?? FULL)}
            onpointerdowncapture={() => (app.active = tab.id)} onfocusincapture={() => rect && (app.active = tab.id)}>
            {#if tab.kind === "files"}<Files {tab} visible={!!rect} />{:else}<Terminal {tab} visible={!!rect} {active} {dock} />{/if}
          </div>
        {/each}
        {#each shown.bars as b}
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <div class="divider" class:row={b.split.row} style={edge(b)} onpointerdown={(e) => resize(e, b)} ondblclick={() => (b.split.at = 0.5)}></div>
        {/each}
        {#if held}
          <div class="catch"></div>
          {#if drop && drop !== "bar"}<div class="zone" style={place(drop.zone)}>{#if held.alone}<span>Second connection to {held.label}</span>{/if}</div>{/if}
        {/if}
      </div>
      <div class="dock" bind:this={dock}></div>
    </main>
    {#if picking}<Picker onclose={() => (picking = false)} />{/if}
  </div>
</div>

{#if held}<div class="ghost" style:left="{held.x}px" style:top="{held.y}px"><span class="ellipsis">{held.label}</span></div>{/if}
{#if app.toast}<div class="toast" role="status">{app.toast}</div>{/if}

<style>
  .shell { height: 100%; display: flex; flex-direction: column; }
  .body { position: relative; flex: 1; min-height: 0; display: flex; }
  main { position: relative; flex: 1; min-width: 0; min-height: 0; display: flex; flex-direction: column; }
  main > :global(.page), main > .empty { flex: 1; min-height: 0; height: auto; }
  .area { position: relative; flex: 1; min-height: 0; overflow: hidden; }
  .area.off { position: absolute; inset: 0; z-index: -1; pointer-events: none; }
  .pane { position: absolute; container: pane / inline-size; }
  .pane.off { pointer-events: none; }
  /* Which of the parts gets the keys. */
  .pane.active::after { content: ""; position: absolute; z-index: 6; inset: 0 0 auto; height: 2px; background: var(--pink); pointer-events: none; }
  .divider { position: absolute; z-index: 7; height: 11px; transform: translateY(-50%); cursor: row-resize; touch-action: none; }
  .divider.row { width: 11px; height: auto; transform: translateX(-50%); cursor: col-resize; }
  .divider::before { content: ""; position: absolute; inset: 5px 0; background: var(--line); }
  .divider.row::before { inset: 0 5px; }
  .divider:hover::before, .divider:active::before { background: var(--pink); }
  @media (pointer: coarse) {
    .divider { height: 23px; }
    .divider.row { width: 23px; height: auto; }
    .divider::before { inset: 11px 0; }
    .divider.row::before { inset: 0 11px; }
  }
  .catch { position: absolute; inset: 0; z-index: 8; }
  .zone { position: absolute; z-index: 9; display: grid; place-items: center; padding: 12px; border: 2px solid var(--pink); border-radius: 10px; background: color-mix(in srgb, var(--pink) 22%, transparent); pointer-events: none; transition: left 0.1s, top 0.1s, width 0.1s, height 0.1s; }
  .zone span { padding: 6px 12px; border-radius: 8px; background: var(--surface); font-weight: 600; text-align: center; }
  .dock { flex: none; }
  nav { flex: none; width: 196px; padding: 14px 10px; display: flex; flex-direction: column; gap: 4px; background: var(--deep); }
  .terminal nav { display: none; }
  nav button { display: flex; align-items: center; gap: 12px; min-height: 44px; padding: 0 12px; border-radius: 10px; color: var(--muted); font-weight: 550; }
  nav button:hover { color: var(--text); }
  nav button.on { background: var(--surface); color: var(--text); }
  nav button.on :global(svg) { color: var(--pink); }
  nav .alert span::after { content: ""; display: inline-block; width: 8px; height: 8px; margin-left: 6px; border-radius: 50%; background: var(--danger); }
  .tabs { flex: none; display: flex; align-items: center; gap: 3px; height: 38px; padding: 0 5px; background: var(--deep); border-bottom: 1px solid var(--line); }
  /* The bar doubles as the window's title bar; the gap is for its buttons. */
  .tabs.mac { padding-left: 86px; }
  .bar-btn { flex: none; display: grid; place-items: center; width: 38px; height: 30px; border-radius: 8px; color: var(--muted); }
  .bar-btn:hover { color: var(--text); background: var(--raised); }
  .bar-btn.on, .tab.on { background: var(--raised); color: var(--text); }
  .bar-btn.home.on { color: var(--pink); }
  .far { margin-left: auto; }
  .strip { flex: 0 1 auto; min-width: 0; display: flex; gap: 3px; overflow-x: auto; scrollbar-width: none; }
  .tab { flex: 0 0 auto; width: 160px; display: flex; align-items: center; border-radius: 8px; color: var(--muted); }
  .tabs.into { box-shadow: inset 0 0 0 2px var(--pink); }
  .tab.held { opacity: 0.4; }
  .tab.paired { background: var(--bg); }
  .tab.paired.on { background: var(--raised); }
  .tab.next { margin-right: -3px; border-radius: 8px 0 0 8px; }
  .tab.next + .tab { border-radius: 0 8px 8px 0; }
  .tab.next + .tab.next { border-radius: 0; }
  .tab.on { box-shadow: inset 0 -2px 0 var(--pink); }
  .tab:not(.on):hover { background: var(--bg); }
  .title { flex: 1; min-width: 0; display: flex; align-items: center; gap: 7px; height: 30px; padding-left: 10px; font-size: 13px; }
  .x { width: 28px; height: 30px; display: grid; place-items: center; color: var(--muted); }
  .lamp { flex: none; width: 8px; height: 8px; border-radius: 50%; border: 2px solid var(--muted); }
  .lamp.open { border-color: var(--ok); background: var(--ok); }
  .lamp.connecting { border-color: var(--pink); }
  .toast { position: fixed; z-index: 20; left: 50%; bottom: 84px; transform: translateX(-50%); width: max-content; max-width: calc(100% - 32px); padding: 11px 16px; border-radius: 10px; background: var(--text); color: var(--bg); overflow-wrap: anywhere; }

  /* Unfolded Galaxy Fold: icons with captions, room for two panes. */
  @media (max-width: 960px) {
    nav { width: 84px; padding: 10px 6px; }
    nav button { flex-direction: column; justify-content: center; gap: 3px; min-height: 60px; padding: 0; font-size: 11.5px; }
  }
  /* Cover screen and ordinary phones: navigation at the bottom. */
  @media (max-width: 679px) {
    .tab { width: 128px; }
    .body { flex-direction: column-reverse; }
    nav { width: auto; flex-direction: row; padding: 4px 8px; }
    nav button { flex: 1; min-height: 52px; }
    nav button.on { background: none; }
  }
  /* A low screen, or one with the keyboard open. */
  @media (max-height: 440px) {
    .tabs:not(.mac) { height: 32px; }
    .tabs:not(.mac) :is(.bar-btn, .title, .x) { height: 27px; }
  }
</style>
