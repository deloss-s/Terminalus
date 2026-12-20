<script lang="ts">
  import { untrack } from "svelte";
  import Icon from "../lib/Icon.svelte";
  import Confirm from "../lib/Confirm.svelte";
  import { api, type Host } from "../lib/api.ts";
  import { app } from "../lib/state.svelte.ts";

  let { host, onclose }: { host: Host | null; onclose: () => void } = $props();

  const initial = untrack(() => host);
  let label = $state(initial?.label ?? "");
  let address = $state(initial?.address ?? "");
  let port = $state<number | null>(initial?.port ?? 22);
  let username = $state(initial?.username ?? "root");
  let group = $state(initial?.group ?? "");
  let keyId = $state(initial?.keyId ?? "");
  let password = $state("");
  let dropPassword = $state(false);
  let error = $state("");
  let busy = $state(false);
  const groups = $derived([...new Set(app.hosts.map((h) => h.group).filter(Boolean))].sort());

  async function save(connect: boolean) {
    if (!port || !Number.isInteger(port) || port < 1 || port > 65535) {
      error = "The port must be between 1 and 65535";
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
      await api.saveHost({ ...rest, id: null, label: `${rest.label} (copy)`, password: null });
      await app.refresh();
      onclose();
      app.say("Copy created, without the password");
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
    <h2>{initial ? "Edit host" : "New host"}</h2>
    <button class="icon-btn" aria-label="Close" onclick={onclose}><Icon name="close" /></button>
  </div>
  <form onsubmit={(e) => { e.preventDefault(); save(false); }}>
    <div class="pair">
      <label class="field">Address<input bind:value={address} placeholder="192.168.0.10 or example.com" autocapitalize="off" autocomplete="off" spellcheck="false" inputmode="url" /></label>
      <label class="field">Port<input type="number" min="1" max="65535" bind:value={port} /></label>
    </div>
    <label class="field">Name<input bind:value={label} placeholder={address || "Shown in the list"} autocomplete="off" /></label>
    <label class="field">Group<input bind:value={group} list="groups" placeholder="For example, Home" autocomplete="off" /></label>
    <datalist id="groups">{#each groups as g}<option value={g}></option>{/each}</datalist>
    <label class="field">Username<input bind:value={username} autocapitalize="off" autocomplete="off" spellcheck="false" /></label>
    <label class="field">
      SSH key
      <select bind:value={keyId}>
        <option value="">No key</option>
        {#each app.keys as key (key.id)}<option value={key.id}>{key.name} ({key.kind})</option>{/each}
      </select>
    </label>
    <label class="field">
      Password
      <input type="password" bind:value={password} disabled={dropPassword} autocomplete="new-password"
        placeholder={initial?.hasPassword ? "Saved. Type a new one to replace it" : "Optional: asked when you connect"} />
    </label>
    {#if initial?.hasPassword}
      <label class="check"><input type="checkbox" bind:checked={dropPassword} /> Delete the saved password</label>
    {/if}
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    <div class="row">
      <button class="btn primary" disabled={busy}>Save</button>
      <button type="button" class="btn" disabled={busy} onclick={() => save(true)}>Save and connect</button>
    </div>
    {#if initial}
      <button type="button" class="btn" onclick={duplicate}><Icon name="copy" size={18} />Duplicate</button>
      <Confirm label="Delete host" confirm="The host and its saved password will be deleted from this device." onconfirm={remove} />
    {/if}
  </form>
</aside>

<style>
  .pair { display: grid; grid-template-columns: minmax(0, 1fr) 88px; gap: 10px; }
</style>
