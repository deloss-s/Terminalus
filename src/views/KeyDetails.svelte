<script lang="ts">
  import { onDestroy, untrack } from "svelte";
  import Icon from "../lib/Icon.svelte";
  import Confirm from "../lib/Confirm.svelte";
  import Question from "../lib/Question.svelte";
  import { api, type Key, type Question as Q } from "../lib/api.ts";
  import { app, isAndroid } from "../lib/state.svelte.ts";
  import { copy } from "../lib/clipboard.ts";

  let { key, onclose }: { key: Key; onclose: () => void } = $props();

  const commentOf = (k: Key) => k.public.split(" ").slice(2).join(" ");
  let name = $state(untrack(() => key.name));
  let comment = $state(untrack(() => commentOf(key)));
  const changed = $derived(name !== key.name || comment !== commentOf(key));
  let passphrase = $state("");
  let error = $state("");

  let target = $state(untrack(() => app.hosts.find((h) => h.keyId === key.id)?.id ?? app.hosts[0]?.id ?? ""));
  let job = $state("");
  let progress = $state("");
  let question = $state<Q | null>(null);
  let installed = $state(false);

  async function attempt(action: () => Promise<unknown>) {
    error = "";
    try {
      await action();
    } catch (e) {
      error = String(e);
    }
  }

  const save = () =>
    attempt(async () => {
      await api.updateKey(key.id, name, comment);
      await app.refresh();
      app.say("Сохранено");
    });

  const install = () =>
    attempt(async () => {
      installed = false;
      progress = "Подключение";
      job = await api.installKey(target, key.id, (e) => {
        if (e.type === "status") progress = e.text;
        else if (e.type === "closed") {
          progress = "";
          question = null;
          error = e.error ?? "";
          installed = !e.error;
          if (job) api.close(job);
          job = "";
        } else if (e.type !== "ready") question = e;
      });
    }).then(() => {
      if (error) progress = "";
    });

  // Offer to use the key on the host it was just installed on.
  const host = $derived(app.hosts.find((h) => h.id === target));
  const use = () =>
    attempt(async () => {
      const { hasPassword: _, ...rest } = host!;
      await api.saveHost({ ...rest, keyId: key.id, password: null });
      await app.refresh();
      app.say(`${rest.label} теперь использует этот ключ`);
    });

  onDestroy(() => job && api.close(job));
</script>

<aside class="panel">
  <div class="head">
    <h2 class="ellipsis">{key.name}</h2>
    <button class="icon-btn" aria-label="Закрыть" onclick={onclose}><Icon name="close" /></button>
  </div>
  <div class="stack">
    {#if error}<p class="error" role="alert">{error}</p>{/if}

    <div class="stack">
      <p class="muted">{key.kind}, создан {new Date(key.created * 1000).toLocaleDateString("ru")}</p>
      <p class="mono copyable muted">{key.fingerprint}</p>
      <pre class="mono copyable">{key.public}</pre>
      <button class="btn" onclick={() => copy(key.public, "Публичный ключ скопирован")}><Icon name="copy" size={18} />Копировать публичный ключ</button>
    </div>

    {#if app.hosts.length}
      <section class="stack">
        <h2>Установить на сервер</h2>
        <p class="muted small">Добавит публичный ключ в ~/.ssh/authorized_keys выбранного хоста.</p>
        <select bind:value={target} aria-label="Хост" onchange={() => (installed = false)}>
          {#each app.hosts as h (h.id)}<option value={h.id}>{h.label} ({h.username}@{h.address})</option>{/each}
        </select>
        {#if installed}
          <p class="ok">Ключ установлен.</p>
          {#if host && host.keyId !== key.id}<button class="btn" onclick={use}>Входить на {host.label} этим ключом</button>{/if}
        {:else}
          <button class="btn" disabled={!!progress} onclick={install}>{progress ? `${progress}…` : "Установить"}</button>
        {/if}
      </section>
    {/if}

    <section class="stack">
      <h2>Название и комментарий</h2>
      <label class="field">Название<input bind:value={name} autocomplete="off" /></label>
      <label class="field">Комментарий<input bind:value={comment} autocapitalize="off" autocomplete="off" /></label>
      <button class="btn" disabled={!changed} onclick={save}>Сохранить</button>
    </section>

    <section class="stack">
      <h2>Экспорт приватного ключа</h2>
      <label class="field">Защитить паролем (необязательно)<input type="password" bind:value={passphrase} autocomplete="new-password" /></label>
      <div class="row">
        <button class="btn" onclick={() => attempt(async () => copy(await api.exportKey(key.id, passphrase), "Приватный ключ скопирован"))}>Копировать</button>
        {#if !isAndroid}
          <button class="btn" onclick={() => attempt(async () => app.say(`Сохранено: ${await api.exportKeyFile(key.id, passphrase)}`))}>Сохранить в Загрузки</button>
        {/if}
      </div>
    </section>

    <Confirm
      label="Удалить ключ"
      confirm="Восстановить ключ будет нельзя. Хосты, которые его используют, останутся без ключа."
      onconfirm={() => attempt(async () => { await api.deleteKey(key.id); await app.refresh(); onclose(); })}
    />
  </div>
</aside>

{#if question}
  <div class="overlay">
    {#key question}<Question {question} onreply={(r) => { question = null; api.reply(job, r); }} />{/key}
  </div>
{/if}

<style>
  section { border-top: 1px solid var(--line); padding-top: 18px; margin-top: 6px; }
  pre { margin: 0; padding: 12px; border-radius: 10px; background: var(--deep); white-space: pre-wrap; max-height: 170px; overflow-y: auto; }
  .small { font-size: 13px; }
  .ok { color: var(--ok); }
  .overlay { position: fixed; inset: 0; z-index: 10; display: grid; place-items: center; padding: 16px; background: rgb(8 10 11 / 0.7); }
</style>
