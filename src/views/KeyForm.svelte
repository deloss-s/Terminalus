<script lang="ts">
  import Icon from "../lib/Icon.svelte";
  import { api } from "../lib/api.ts";
  import { app } from "../lib/state.svelte.ts";

  let { mode, onclose }: { mode: "generate" | "import"; onclose: (id?: string) => void } = $props();

  let name = $state("");
  let kind = $state("ed25519");
  let comment = $state("");
  let text = $state("");
  let passphrase = $state("");
  let error = $state("");
  let busy = $state(false);

  async function pick(e: Event & { currentTarget: HTMLInputElement }) {
    const file = e.currentTarget.files?.[0];
    if (!file) return;
    if (file.size > 100_000) {
      error = "Файл слишком большой для SSH-ключа";
      return;
    }
    text = await file.text();
    name ||= file.name.replace(/\.(pem|ppk|key|txt)$/i, "");
    error = "";
  }

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    busy = true;
    error = "";
    try {
      const id =
        mode === "generate" ? await api.generateKey(name, kind, comment) : await api.importKey(name, text, passphrase);
      await app.refresh();
      onclose(id);
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }
</script>

<aside class="panel">
  <div class="head">
    <h2>{mode === "generate" ? "Новый ключ" : "Импорт ключа"}</h2>
    <button class="icon-btn" aria-label="Закрыть" onclick={() => onclose()}><Icon name="close" /></button>
  </div>
  <form onsubmit={submit}>
    <label class="field">Название<input bind:value={name} placeholder="Например, homelab" autocomplete="off" /></label>
    {#if mode === "generate"}
      <label class="field">
        Тип
        <select bind:value={kind}>
          <option value="ed25519">Ed25519 (рекомендуется)</option>
          <option value="ecdsa-256">ECDSA P-256</option>
          <option value="ecdsa-384">ECDSA P-384</option>
          <option value="ecdsa-521">ECDSA P-521</option>
          <option value="rsa-4096">RSA 4096</option>
          <option value="rsa-3072">RSA 3072</option>
          <option value="rsa-2048">RSA 2048 (для старых серверов)</option>
        </select>
      </label>
      <label class="field">Комментарий в публичном ключе<input bind:value={comment} placeholder={name || "Как название"} autocapitalize="off" autocomplete="off" /></label>
    {:else}
      <label class="field">
        Приватный ключ
        <textarea rows="9" bind:value={text} placeholder="-----BEGIN OPENSSH PRIVATE KEY-----" autocapitalize="off" autocomplete="off" spellcheck="false"></textarea>
      </label>
      <label class="btn file">Выбрать файл<input type="file" onchange={pick} /></label>
      <label class="field">Пароль ключа, если есть<input type="password" bind:value={passphrase} autocomplete="off" /></label>
      <p class="muted small">Подходят форматы OpenSSH, PEM и PuTTY (.ppk). Пароль нужен один раз: дальше ключ хранится в зашифрованном хранилище приложения.</p>
    {/if}
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    <button class="btn primary" disabled={busy}>
      {mode === "generate" ? (busy ? "Создаю ключ…" : "Создать ключ") : "Импортировать"}
    </button>
  </form>
</aside>

<style>
  .file { position: relative; justify-self: start; }
  .file input { position: absolute; inset: 0; opacity: 0; min-height: 0; cursor: pointer; }
  .file:focus-within { outline: 2px solid var(--accent); }
  .small { font-size: 13px; }
</style>
