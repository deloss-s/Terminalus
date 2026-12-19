<script lang="ts">
  import Icon from "../lib/Icon.svelte";
  import HostForm from "./HostForm.svelte";
  import { app } from "../lib/state.svelte.ts";
  import { api, type Host } from "../lib/api.ts";
  import { parseTarget } from "../lib/address.ts";

  // `group` is the open folder, null is the top level.
  let { editing = $bindable(), group = $bindable() }: { editing: Host | "new" | null; group: string | null } = $props();
  let query = $state("");
  let rows = $state(localStorage.getItem("hostRows") === "1");

  const COLORS = ["#4fb3e8", "#ff7a5c", "#f0bd4c", "#5fd0a5", "#b48cf2", "#f07fb4", "#a6cf5a"];
  const groups = $derived([...new Set(app.hosts.map((h) => h.group).filter(Boolean))].sort((a, b) => a.localeCompare(b)));
  const color = (name: string) => (name ? COLORS[groups.indexOf(name) % COLORS.length] : "#95a19f");
  const count = (name: string) => app.hosts.filter((h) => h.group === name).length;

  const q = $derived(query.trim().toLowerCase());
  const target = $derived(parseTarget(query));
  const open = $derived(group !== null && groups.includes(group) ? group : null);
  const hosts = $derived(
    app.hosts
      .filter((h) => open === null || h.group === open)
      .filter((h) => !q || `${h.label} ${h.username}@${h.address} ${h.group}`.toLowerCase().includes(q))
      .sort((a, b) => a.label.localeCompare(b.label, undefined, { numeric: true })),
  );
  const folders = $derived(open === null ? groups.filter((g) => !q || g.toLowerCase().includes(q)) : []);
  const online = (h: Host) => app.tabs.some((t) => t.host.id === h.id && t.state === "open");

  /** Connects to a typed address, reusing the saved host when there is one. */
  async function quickConnect(e: SubmitEvent) {
    e.preventDefault();
    if (!target) {
      if (hosts.length === 1) app.connect(hosts[0]);
      return;
    }
    const same = (h: Host) => h.address === target.address && h.port === target.port && h.username === target.username;
    let host = app.hosts.find(same);
    if (!host) {
      try {
        const id = await api.saveHost({ id: null, label: "", group: open ?? "", keyId: null, password: null, ...target });
        await app.refresh();
        host = app.hosts.find((h) => h.id === id);
      } catch (e) {
        app.say(String(e));
      }
    }
    query = "";
    if (host) app.connect(host);
  }

  function toggleRows() {
    rows = !rows;
    localStorage.setItem("hostRows", rows ? "1" : "0");
  }
</script>

<div class="page" class:split={editing}>
  <div class="main">
    <form class="quick" onsubmit={quickConnect}>
      <label>
        <Icon name="search" size={18} />
        <input placeholder="Найти хост или ввести user@адрес" aria-label="Поиск и быстрое подключение" bind:value={query} autocapitalize="off" autocomplete="off" spellcheck="false" />
      </label>
      <button class="btn" disabled={!target && hosts.length !== 1}>Подключить</button>
    </form>
    <div class="tools">
      <button class="btn primary" onclick={() => (editing = "new")}><Icon name="plus" />Новый хост</button>
      <button class="icon-btn" aria-label={rows ? "Показать плиткой" : "Показать списком"} onclick={toggleRows}><Icon name={rows ? "grid" : "list"} /></button>
    </div>

    {#if open !== null}
      <nav class="crumbs" aria-label="Путь">
        <button onclick={() => (group = null)}>Все хосты</button><span class="muted">/</span><strong class="ellipsis">{open}</strong>
      </nav>
    {/if}

    {#if folders.length}
      <h2 class="section-title">Группы</h2>
      <ul class="cards" class:rows>
        {#each folders as name (name)}
          <li class="card-item" style="--c: {color(name)}">
            <button class="card-main" onclick={() => { group = name; query = ""; }}>
              <span class="tile"><Icon name="folder" /></span>
              <span class="card-text"><strong class="ellipsis">{name}</strong><span class="sub">Хостов: {count(name)}</span></span>
            </button>
          </li>
        {/each}
      </ul>
    {/if}

    {#if hosts.length}
      <h2 class="section-title">Хосты</h2>
      <ul class="cards" class:rows>
        {#each hosts as host (host.id)}
          <li class="card-item" class:selected={editing === host} style="--c: {color(host.group)}">
            <button class="card-main" onclick={() => app.connect(host)}>
              <span class="tile" class:live={online(host)}><Icon name="hosts" /></span>
              <span class="card-text">
                <strong class="ellipsis">{host.label}</strong>
                <span class="sub ellipsis">{host.username}@{host.address}{host.port === 22 ? "" : `:${host.port}`}</span>
              </span>
            </button>
            <button class="icon-btn" aria-label="Файлы {host.label}" title="Файлы" onclick={() => app.connect(host, "files")}><Icon name="folder" size={18} /></button>
            <button class="icon-btn" aria-label="Изменить {host.label}" onclick={() => (editing = host)}><Icon name="edit" size={18} /></button>
          </li>
        {/each}
      </ul>
    {:else if app.hosts.length && !folders.length}
      <p class="muted">{target ? "Такого хоста ещё нет. При подключении он сохранится в списке." : `Ничего не найдено по запросу «${query}».`}</p>
    {:else if app.loaded && !app.hosts.length}
      <div class="empty">
        <h2>Пока нет ни одного сервера</h2>
        <p class="muted">Введите user@адрес в строке сверху или создайте хост с ключом и группой.</p>
      </div>
    {/if}
  </div>

  {#if editing}
    {#key editing}
      <HostForm host={editing === "new" ? null : editing} group={open ?? ""} onclose={() => (editing = null)} />
    {/key}
  {/if}
</div>

<style>
  .card-item .icon-btn { width: 38px; }
  .card-item .icon-btn:last-child { margin-right: 4px; }
  .quick { display: flex; gap: 8px; margin-bottom: 12px; }
  .quick label { position: relative; flex: 1; min-width: 0; color: var(--muted); }
  .quick label :global(svg) { position: absolute; left: 12px; top: 12px; }
  .quick input { padding-left: 38px; }
  .tools { display: flex; justify-content: space-between; margin-bottom: 18px; }
  .crumbs { display: flex; gap: 8px; margin-bottom: 16px; }
  .crumbs button { color: var(--accent); }
</style>
