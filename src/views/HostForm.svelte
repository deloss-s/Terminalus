<script lang="ts">
  import { untrack } from "svelte";
  import Icon from "../lib/Icon.svelte";
  import Confirm from "../lib/Confirm.svelte";
  import { api, type Host } from "../lib/api.ts";
  import { app } from "../lib/state.svelte.ts";

  let { host, group: inGroup = "", onclose }: { host: Host | null; group?: string; onclose: () => void } = $props();

  const initial = untrack(() => host);
  let label = $state(initial?.label ?? "");
  let address = $state(initial?.address ?? "");
  let port = $state<number | null>(initial?.port ?? 22);
  let username = $state(initial?.username ?? "root");
  let group = $state(untrack(() => initial?.group ?? inGroup));
  let keyId = $state(initial?.keyId ?? "");
  let password = $state("");
  let dropPassword = $state(false);
  let error = $state("");
  let busy = $state(false);
  const groups = $derived([...new Set(app.hosts.map((h) => h.group).filter(Boolean))].sort());

  async function save(connect: boolean) {
    if (!port || !Number.isInteger(port) || port < 1 || port > 65535) {
      error = "Порт должен быть от 1 до 65535";
      return;
    }
    busy = true;
    error = "";
    try {
      const id = await api.saveHost({
        id: initial?.id ?? null,
        label,
        address,
        port,
        username,
        group,
        keyId: keyId || null,
        password: password || (dropPassword ? "" : null),
      });
      await app.refresh();
      onclose();
      const saved = app.hosts.find((h) => h.id === id);
      if (connect && saved) app.connect(saved);
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  async function duplicate() {
    try {
      const { hasPassword: _, ...rest } = initial!;
      await api.saveHost({ ...rest, id: null, label: `${rest.label} (копия)`, password: null });
      await app.refresh();
      onclose();
      app.say("Копия создана, пароль в неё не переносится");
    } catch (e) {
      error = String(e);
    }
  }

  async function remove() {
    try {
      await api.deleteHost(initial!.id);
      await app.refresh();
      onclose();
    } catch (e) {
      error = String(e);
    }
  }
</script>

<aside class="panel">
  <div class="head">
    <h2>{initial ? "Изменить хост" : "Новый хост"}</h2>
    <button class="icon-btn" aria-label="Закрыть" onclick={onclose}><Icon name="close" /></button>
  </div>
  <form onsubmit={(e) => { e.preventDefault(); save(false); }}>
    <div class="pair">
      <label class="field">Адрес<input bind:value={address} placeholder="192.168.0.10 или example.com" autocapitalize="off" autocomplete="off" spellcheck="false" inputmode="url" /></label>
      <label class="field">Порт<input type="number" min="1" max="65535" bind:value={port} /></label>
    </div>
    <label class="field">Название<input bind:value={label} placeholder={address || "Как в списке"} autocomplete="off" /></label>
    <label class="field">Группа<input bind:value={group} list="groups" placeholder="Например, Дом" autocomplete="off" /></label>
    <datalist id="groups">{#each groups as g}<option value={g}></option>{/each}</datalist>
    <label class="field">Имя пользователя<input bind:value={username} autocapitalize="off" autocomplete="off" spellcheck="false" /></label>
    <label class="field">
      SSH-ключ
      <select bind:value={keyId}>
        <option value="">Без ключа</option>
        {#each app.keys as key (key.id)}<option value={key.id}>{key.name} ({key.kind})</option>{/each}
      </select>
    </label>
    <label class="field">
      Пароль
      <input type="password" bind:value={password} disabled={dropPassword} autocomplete="new-password"
        placeholder={initial?.hasPassword ? "Сохранён. Введите новый, чтобы заменить" : "Можно не сохранять: спросит при входе"} />
    </label>
    {#if initial?.hasPassword}
      <label class="check"><input type="checkbox" bind:checked={dropPassword} /> Удалить сохранённый пароль</label>
    {/if}
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    <div class="row">
      <button class="btn primary" disabled={busy}>Сохранить</button>
      <button type="button" class="btn" disabled={busy} onclick={() => save(true)}>Сохранить и подключиться</button>
    </div>
    {#if initial}
      <button type="button" class="btn" onclick={duplicate}><Icon name="copy" size={18} />Дублировать</button>
      <Confirm label="Удалить хост" confirm="Хост и его сохранённый пароль будут удалены с этого устройства." onconfirm={remove} />
    {/if}
  </form>
</aside>

<style>
  .pair { display: grid; grid-template-columns: minmax(0, 1fr) 88px; gap: 10px; }
</style>
