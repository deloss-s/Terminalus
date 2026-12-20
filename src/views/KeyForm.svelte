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
      error = "The file is too large for an SSH key";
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
    <h2>{mode === "generate" ? "New key" : "Import key"}</h2>
    <button class="icon-btn" aria-label="Close" onclick={() => onclose()}><Icon name="close" /></button>
  </div>
  <form onsubmit={submit}>
    <label class="field">Name<input bind:value={name} placeholder="For example, homelab" autocomplete="off" /></label>
    {#if mode === "generate"}
      <label class="field">
        Type
        <select bind:value={kind}>
          <option value="ed25519">Ed25519 (recommended)</option>
          <option value="ecdsa-256">ECDSA P-256</option>
          <option value="ecdsa-384">ECDSA P-384</option>
          <option value="ecdsa-521">ECDSA P-521</option>
          <option value="rsa-4096">RSA 4096</option>
          <option value="rsa-3072">RSA 3072</option>
          <option value="rsa-2048">RSA 2048 (for old servers)</option>
        </select>
      </label>
      <label class="field">Comment in the public key<input bind:value={comment} placeholder={name || "Same as the name"} autocapitalize="off" autocomplete="off" /></label>
    {:else}
      <label class="field">
        Private key
        <textarea rows="9" bind:value={text} placeholder="-----BEGIN OPENSSH PRIVATE KEY-----" autocapitalize="off" autocomplete="off" spellcheck="false"></textarea>
      </label>
      <label class="btn file">Choose file<input type="file" onchange={pick} /></label>
      <label class="field">Passphrase, if there is one<input type="password" bind:value={passphrase} autocomplete="off" /></label>
      <p class="muted small">OpenSSH, PEM and PuTTY (.ppk) formats work. The passphrase is needed once: after that the key is kept in the app's encrypted vault.</p>
    {/if}
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    <button class="btn primary" disabled={busy}>
      {mode === "generate" ? (busy ? "Generating…" : "Generate key") : "Import"}
    </button>
  </form>
</aside>

<style>
  .file { position: relative; justify-self: start; }
  .file input { position: absolute; inset: 0; opacity: 0; min-height: 0; cursor: pointer; }
  .file:focus-within { outline: 2px solid var(--accent); }
  .small { font-size: 13px; }
</style>
