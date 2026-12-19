<script lang="ts">
  import { onMount } from "svelte";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import Icon from "../lib/Icon.svelte";
  import Cover from "../lib/Cover.svelte";
  import Confirm from "../lib/Confirm.svelte";
  import { api, type Entry, type LocalFile, type Progress, type Question } from "../lib/api.ts";
  import { app, isAndroid, type Tab } from "../lib/state.svelte.ts";
  import { crumbs, size } from "../lib/format.ts";

  let { tab, visible }: { tab: Tab; visible: boolean } = $props();

  type Transfer = Progress & { id: string; name: string; up: boolean; state: "run" | "done" | "failed"; error: string };

  let session = $state("");
  let status = $state("");
  let error = $state("");
  let question = $state<Question | null>(null);
  let alive = true;
  let attempt = 0;

  let path = $state("");
  let entries = $state<Entry[]>([]);
  let loading = $state(false);
  let notice = $state("");
  let hidden = $state(localStorage.getItem("showHidden") === "1");
  let selected = $state<Entry | null>(null);
  let newName = $state("");
  let folderName = $state<string | null>(null);
  let transfers = $state<Transfer[]>([]);
  let conflict = $state<{ name: string; answer: (replace: boolean) => void } | null>(null);
  let dropping = $state(false);
  let trail = $state<HTMLDivElement>();
  let next = 1;

  // Long paths: keep the current folder in view.
  $effect(() => {
    if (path && trail) trail.scrollLeft = trail.scrollWidth;
  });

  const shown = $derived(
    entries
      .filter((e) => hidden || !e.name.startsWith("."))
      .sort((a, b) => Number(b.dir) - Number(a.dir) || a.name.localeCompare(b.name, undefined, { numeric: true })),
  );
  const date = (s: number) =>
    new Date(s * 1000).toLocaleString("ru", { day: "2-digit", month: "2-digit", year: "numeric", hour: "2-digit", minute: "2-digit" });

  async function connect() {
    const mine = ++attempt;
    const current = () => alive && mine === attempt;
    if (session) api.close(session);
    session = "";
    [error, question, status] = ["", null, "Подключение"];
    tab.state = "connecting";
    try {
      const id = await api.openFiles(tab.host.id, (e) => {
        if (!current()) return;
        if (e.type === "status") status = e.text;
        else if (e.type === "ready") {
          status = "";
          tab.state = "open";
          app.refresh();
          if (session) open(path || ".");
        } else if (e.type === "closed") {
          tab.state = "closed";
          [status, question, error] = ["", null, e.error ?? "Соединение закрыто"];
        } else question = e;
      });
      if (!current()) return void api.close(id);
      session = id;
      // Ready may come before the id. After a reconnect, stay in the same folder.
      if (tab.state !== "connecting") open(path || ".");
    } catch (e) {
      tab.state = "closed";
      [status, error] = ["", String(e)];
    }
  }

  let request = 0;
  async function open(target: string) {
    const mine = ++request;
    loading = true;
    try {
      const listing = await api.list(session, target);
      if (mine !== request) return;
      if (listing.path !== path) [selected, folderName] = [null, null];
      [path, entries, notice] = [listing.path, listing.entries, ""];
      if (selected) selected = entries.find((e) => e.name === selected!.name) ?? null;
    } catch (e) {
      if (mine === request) notice = String(e);
    } finally {
      if (mine === request) loading = false;
    }
  }
  const reload = () => open(path);

  async function attemptTo(action: () => Promise<unknown>) {
    notice = "";
    try {
      await action();
      await reload();
      return true;
    } catch (e) {
      notice = String(e);
      return false;
    }
  }

  function pick(entry: Entry) {
    if (entry.dir) return open(`${path === "/" ? "" : path}/${entry.name}`);
    details(entry);
  }
  function details(entry: Entry) {
    [selected, newName] = [entry, entry.name];
  }

  async function run(name: string, up: boolean, work: (id: string, report: (p: Progress) => void) => Promise<unknown>) {
    transfers.push({ id: `${tab.id}-${next++}`, name, up, state: "run", error: "", done: 0, total: null });
    const t = transfers[transfers.length - 1];
    try {
      const went = await work(t.id, (p) => Object.assign(t, p));
      if (went === false) transfers = transfers.filter((x) => x.id !== t.id);
      else t.state = "done";
    } catch (e) {
      [t.state, t.error] = ["failed", String(e)];
    }
  }

  const download = (entry: Entry) => {
    const dir = path;
    return run(entry.name, false, (transfer, report) =>
      api.download({ id: session, transfer, dir, name: entry.name }, report),
    );
  };

  async function upload(files: LocalFile[]) {
    const dir = path;
    for (const file of files) {
      let overwrite = false;
      if (dir === path && entries.some((e) => e.name === file.name)) {
        overwrite = await new Promise<boolean>((answer) => (conflict = { name: file.name, answer }));
        conflict = null;
        if (!overwrite) continue;
      }
      await run(file.name, true, (transfer, report) =>
        api.upload({ id: session, transfer, source: file.source, dir, name: file.name, overwrite }, report),
      );
      if (dir === path) await reload();
    }
  }

  onMount(() => {
    connect();
    const drop = isAndroid
      ? null
      : getCurrentWebview().onDragDropEvent(async ({ payload }) => {
          if (!visible || tab.state !== "open") return;
          dropping = payload.type === "enter" || payload.type === "over";
          if (payload.type === "drop") upload(await api.describeFiles(payload.paths));
        });
    return () => {
      alive = false;
      drop?.then((stop) => stop());
      transfers.filter((t) => t.state === "run").forEach((t) => api.cancelTransfer(t.id));
      if (session) api.close(session);
    };
  });

  const focus = (node: HTMLInputElement) => node.focus();
</script>

<div class="wrap" class:hidden={!visible}>
  <div class="page" class:split={selected}>
    <div class="main">
      <div class="tools">
        <button class="icon-btn" aria-label="На уровень выше" title="На уровень выше" disabled={path === "/"} onclick={() => open(`${path}/..`)}><Icon name="up" /></button>
        <div class="crumbs" bind:this={trail}>
          {#each crumbs(path) as c, i (c.path)}
            {#if i > 1}<span class="muted">/</span>{/if}<button onclick={() => open(c.path)}>{c.name}</button>
          {/each}
        </div>
        <button class="icon-btn" aria-label="Обновить" title="Обновить" onclick={reload}><Icon name="refresh" /></button>
      </div>
      <div class="row actions">
        <button class="btn primary" onclick={async () => upload(await api.pickFiles())}><Icon name="upload" size={18} />Загрузить</button>
        <button class="btn" onclick={() => (folderName = "")}><Icon name="plus" size={18} />Папка</button>
        <label class="check"><input type="checkbox" bind:checked={hidden} onchange={() => localStorage.setItem("showHidden", hidden ? "1" : "0")} /> Скрытые</label>
      </div>

      {#if folderName !== null}
        <form class="row" onsubmit={async (e) => { e.preventDefault(); if (await attemptTo(() => api.mkdir(session, path, folderName!))) folderName = null; }}>
          <input class="grow" placeholder="Имя папки" aria-label="Имя папки" bind:value={folderName} use:focus autocapitalize="off" autocomplete="off" />
          <button class="btn primary">Создать</button>
          <button type="button" class="btn" onclick={() => (folderName = null)}>Отмена</button>
        </form>
      {/if}
      {#if notice}<p class="error" role="alert">{notice}</p>{/if}

      <ul class:dim={loading}>
        {#each shown as entry (entry.name)}
          <li class:selected={selected?.name === entry.name}>
            <button class="file" onclick={() => pick(entry)}>
              <span class="kind" class:dir={entry.dir}><Icon name={entry.dir ? "folder" : "file"} /></span>
              <span class="name ellipsis">{entry.name}{#if entry.link}<span class="muted"> (ссылка)</span>{/if}</span>
              <span class="meta muted">{entry.dir ? "" : size(entry.size)}</span>
              <span class="when muted">{entry.modified ? date(entry.modified) : ""}</span>
            </button>
            <button class="icon-btn" aria-label="Действия: {entry.name}" onclick={() => details(entry)}><Icon name="edit" size={18} /></button>
          </li>
        {:else}
          {#if !loading && path}<li class="muted none">{entries.length ? "Здесь только скрытые файлы" : "Папка пуста"}</li>{/if}
        {/each}
      </ul>
    </div>

    {#if selected}
      {@const entry = selected}
      <aside class="panel">
        <div class="head">
          <h2 class="ellipsis">{entry.name}</h2>
          <button class="icon-btn" aria-label="Закрыть" onclick={() => (selected = null)}><Icon name="close" /></button>
        </div>
        <div class="stack">
          <p class="muted">
            {entry.dir ? "Папка" : `Файл, ${size(entry.size)}`}<br />
            {#if entry.modified}Изменён {date(entry.modified)}<br />{/if}
            <span class="mono">{entry.permissions}</span>
          </p>
          {#if !entry.dir}
            <button class="btn primary" onclick={() => download(entry)}><Icon name="download" size={18} />Скачать</button>
          {/if}
          <form onsubmit={async (e) => { e.preventDefault(); if (await attemptTo(() => api.rename(session, path, entry.name, newName))) selected = null; }}>
            <label class="field">Имя<input bind:value={newName} autocapitalize="off" autocomplete="off" spellcheck="false" /></label>
            <button class="btn" disabled={newName === entry.name}>Переименовать</button>
          </form>
          {#key entry.name}
            <Confirm
              label="Удалить"
              confirm={entry.dir && !entry.link ? `Папка «${entry.name}» и всё её содержимое будут удалены с сервера безвозвратно.` : `«${entry.name}» будет удалён с сервера безвозвратно.`}
              onconfirm={async () => { if (await attemptTo(() => api.remove(session, path, entry.name))) selected = null; }}
            />
          {/key}
        </div>
      </aside>
    {/if}
  </div>

  {#if transfers.length}
    <div class="transfers">
      {#each transfers as t (t.id)}
        <div class="transfer">
          <Icon name={t.up ? "upload" : "download"} size={16} />
          <span class="ellipsis grow">{t.name}</span>
          <span class="muted note" class:error={t.state === "failed"}>
            {t.state === "failed" ? t.error : t.state === "done" ? `Готово, ${size(t.done)}` : t.total ? `${size(t.done)} из ${size(t.total)}` : size(t.done)}
          </span>
          <button class="icon-btn small" aria-label={t.state === "run" ? `Отменить ${t.name}` : `Убрать ${t.name}`}
            onclick={() => (t.state === "run" ? api.cancelTransfer(t.id) : (transfers = transfers.filter((x) => x.id !== t.id)))}><Icon name="close" size={14} /></button>
          {#if t.state === "run"}<progress max={t.total ?? undefined} value={t.total ? t.done : undefined}></progress>{/if}
        </div>
      {/each}
    </div>
  {/if}

  {#if dropping}<div class="drop">Отпустите, чтобы загрузить в {path}</div>{/if}
  {#if conflict}
    <div class="overlay">
      <div class="ask stack" role="alertdialog" aria-label="Файл уже есть">
        <h2>Заменить файл?</h2>
        <p>«{conflict.name}» уже есть в этой папке. Старое содержимое будет потеряно.</p>
        <div class="row">
          <button class="btn danger" onclick={() => conflict!.answer(true)}>Заменить</button>
          <button class="btn" onclick={() => conflict!.answer(false)}>Пропустить</button>
        </div>
      </div>
    </div>
  {/if}
  <Cover {tab} {question} {status} {error} onretry={connect} onreply={(r) => { question = null; api.reply(session, r); }} />
</div>

<style>
  .wrap { position: absolute; inset: 0; display: flex; flex-direction: column; background: var(--bg); }
  .hidden { visibility: hidden; pointer-events: none; }
  .page { flex: 1; min-height: 0; }
  .grow { flex: 1; min-width: 0; }
  .tools { display: flex; align-items: center; gap: 6px; margin-bottom: 10px; }
  .tools .icon-btn:disabled { opacity: 0.35; }
  .crumbs { flex: 1; min-width: 0; display: flex; align-items: center; gap: 6px; overflow-x: auto; white-space: nowrap; scrollbar-width: none; }
  .crumbs button { min-height: 36px; font-weight: 550; }
  .crumbs button:last-of-type { color: var(--accent); }
  .actions { margin-bottom: 14px; }
  form.row { margin-bottom: 14px; flex-wrap: nowrap; }
  ul { list-style: none; margin: 10px 0 0; padding: 0; transition: opacity 0.15s; }
  .dim { opacity: 0.55; }
  li { display: flex; align-items: center; border-radius: 10px; }
  li:hover, li.selected { background: var(--surface); }
  li.none { padding: 24px 8px; }
  li.none:hover { background: none; }
  .file { flex: 1; min-width: 0; display: flex; align-items: center; gap: 12px; min-height: 46px; padding: 0 8px; text-align: left; }
  .kind { display: grid; color: var(--muted); }
  .kind.dir { color: var(--accent); }
  .name { flex: 1; min-width: 0; }
  .meta, .when { font-size: 13px; white-space: nowrap; }
  .when { width: 124px; text-align: right; }
  .split .when { display: none; }
  .transfers { flex: none; max-height: 34%; overflow-y: auto; padding: 8px 16px; background: var(--deep); border-top: 1px solid var(--line); }
  .transfer { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 10px; font-size: 13.5px; }
  .note { max-width: 60%; }
  .note.error { color: var(--danger); }
  .small { width: 34px; height: 34px; }
  progress { flex-basis: 100%; height: 4px; appearance: none; border: 0; border-radius: 2px; overflow: hidden; background: var(--line); }
  progress::-webkit-progress-bar { background: var(--line); }
  progress::-webkit-progress-value { background: var(--accent); }
  .drop { position: absolute; inset: 12px; z-index: 3; display: grid; place-items: center; border: 2px dashed var(--accent); border-radius: 14px; background: rgb(14 17 19 / 0.85); pointer-events: none; }
  .overlay { position: absolute; inset: 0; z-index: 4; display: grid; place-items: center; padding: 16px; background: rgb(14 17 19 / 0.8); }
  .ask { width: min(400px, 100%); padding: 20px; border-radius: 14px; background: var(--surface); }
  @media (max-width: 679px) { .when { display: none; } }
</style>
