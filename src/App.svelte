<script lang="ts">
  import { onMount } from "svelte";
  import { onBackButtonPress } from "@tauri-apps/api/app";
  import Icon from "./lib/Icon.svelte";
  import Hosts from "./views/Hosts.svelte";
  import Keys from "./views/Keys.svelte";
  import Known from "./views/Known.svelte";
  import Files from "./views/Files.svelte";
  import Terminal from "./views/Terminal.svelte";
  import { app, isAndroid, type View } from "./lib/state.svelte.ts";
  import type { Host } from "./lib/api.ts";

  let editing = $state<Host | "new" | null>(null);
  let group = $state<string | null>(null);
  let keyPanel = $state<string | null>(null);

  const nav = [
    { view: "hosts", label: "Хосты" },
    { view: "keys", label: "Ключи" },
    { view: "known", label: "Доверенные" },
  ] as const;

  onMount(() => void app.refresh());

  /** Where Android's back button leads; null lets the system close the app. */
  const back = $derived.by((): (() => void) | null => {
    if (app.view === "hosts") return editing ? () => (editing = null) : group !== null ? () => (group = null) : null;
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
</script>

<div class="shell" class:terminal={app.view === "terminal"}>
  {#if app.tabs.length}
    <div class="tabs">
      <button class="home" class:on={app.view !== "terminal"} aria-label="К списку хостов" onclick={() => app.view === "terminal" && go("hosts")}><Icon name="hosts" size={18} /></button>
      <div class="strip">
        {#each app.tabs as tab (tab.id)}
          <div class="tab" class:on={app.view === "terminal" && app.active === tab.id}>
            <button class="title" onclick={() => app.show(tab.id)}><span class="lamp {tab.state}"></span>{#if tab.kind === "files"}<Icon name="folder" size={16} />{/if}<span class="ellipsis">{tab.host.label}</span></button>
            <button class="x" aria-label="Закрыть {tab.host.label}" onclick={() => app.closeTab(tab.id)}><Icon name="close" size={14} /></button>
          </div>
        {/each}
      </div>
      {#if current}
        {@const other = current.kind === "files" ? "terminal" : "files"}
        <button class="icon-btn" aria-label={other === "files" ? "Файлы" : "Терминал"} title={other === "files" ? "Файлы" : "Терминал"} onclick={() => app.connect(current.host, other)}><Icon name={other === "files" ? "folder" : "terminal"} size={18} /></button>
      {/if}
      {#if current?.kind === "terminal"}
        <button class="icon-btn" aria-label="Мельче" onclick={() => app.zoom(-1)}><Icon name="minus" size={18} /></button>
        <button class="icon-btn" aria-label="Крупнее" onclick={() => app.zoom(1)}><Icon name="plus" size={18} /></button>
      {/if}
    </div>
  {/if}
  <div class="body">
    <nav>
      {#each nav as item}
        <button class:on={app.view === item.view} aria-current={app.view === item.view ? "page" : undefined} onclick={() => go(item.view)}>
          <Icon name={item.view} size={22} /><span>{item.label}</span>
        </button>
      {/each}
    </nav>
    <main>
      {#if app.fatal}
        <div class="empty"><h2>Хранилище не открылось</h2><p class="error">{app.fatal}</p><button class="btn" onclick={() => location.reload()}>Повторить</button></div>
      {:else if app.view === "hosts"}<Hosts bind:editing bind:group />
      {:else if app.view === "keys"}<Keys bind:panel={keyPanel} />
      {:else if app.view === "known"}<Known />
      {/if}
      {#each app.tabs as tab (tab.id)}
        {@const visible = app.view === "terminal" && app.active === tab.id}
        {#if tab.kind === "files"}<Files {tab} {visible} />{:else}<Terminal {tab} {visible} />{/if}
      {/each}
    </main>
  </div>
</div>

{#if app.toast}<div class="toast" role="status">{app.toast}</div>{/if}

<style>
  .shell { height: 100%; display: flex; flex-direction: column; }
  .body { flex: 1; min-height: 0; display: flex; }
  main { position: relative; flex: 1; min-width: 0; min-height: 0; }
  nav { flex: none; width: 196px; padding: 14px 10px; display: flex; flex-direction: column; gap: 4px; background: var(--deep); }
  .terminal nav { display: none; }
  nav button { display: flex; align-items: center; gap: 12px; min-height: 44px; padding: 0 12px; border-radius: 10px; color: var(--muted); font-weight: 550; }
  nav button:hover { color: var(--text); }
  nav button.on { background: var(--surface); color: var(--text); }
  nav button.on :global(svg) { color: var(--accent); }
  .tabs { flex: none; display: flex; align-items: center; gap: 4px; padding: 6px 8px; background: var(--deep); border-bottom: 1px solid var(--line); }
  .home { flex: none; display: grid; place-items: center; width: 46px; height: 38px; border-radius: 9px; color: var(--muted); }
  .home.on, .tab.on { background: var(--raised); color: var(--text); }
  .strip { flex: 1; min-width: 0; display: flex; gap: 4px; overflow-x: auto; scrollbar-width: none; }
  .tab { flex: 0 1 190px; min-width: 112px; display: flex; align-items: center; border-radius: 9px; color: var(--muted); }
  .tab:not(.on):hover { background: var(--bg); }
  .title { flex: 1; min-width: 0; display: flex; align-items: center; gap: 9px; height: 38px; padding-left: 12px; font-size: 14px; }
  .x { width: 32px; height: 38px; display: grid; place-items: center; color: var(--muted); }
  .lamp { flex: none; width: 9px; height: 9px; border-radius: 50%; border: 2px solid var(--muted); }
  .lamp.open { border-color: var(--ok); background: var(--ok); }
  .lamp.connecting { border-color: var(--accent); }
  .toast { position: fixed; z-index: 20; left: 50%; bottom: 84px; transform: translateX(-50%); width: max-content; max-width: calc(100% - 32px); padding: 11px 16px; border-radius: 10px; background: var(--text); color: var(--bg); overflow-wrap: anywhere; }

  /* Unfolded Galaxy Fold: icons with captions, room for two panes. */
  @media (max-width: 960px) {
    nav { width: 84px; padding: 10px 6px; }
    nav button { flex-direction: column; justify-content: center; gap: 3px; min-height: 60px; padding: 0; font-size: 11.5px; }
  }
  /* Cover screen and ordinary phones: navigation at the bottom. */
  @media (max-width: 679px) {
    .body { flex-direction: column-reverse; }
    nav { width: auto; flex-direction: row; padding: 4px 8px; }
    nav button { flex: 1; min-height: 52px; }
    nav button.on { background: none; }
  }
</style>
