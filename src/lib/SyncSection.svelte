<script lang="ts">
  import Confirm from "./Confirm.svelte";
  import Question from "./Question.svelte";
  import { app } from "./state.svelte.ts";
  import { sync, type SyncResult } from "./sync.svelte.ts";
  import type { SyncSetup } from "./api.ts";

  let chosen = $state("");
  const target = $derived(app.sorted.some((h) => h.id === chosen) ? chosen : (app.sorted[0]?.id ?? ""));
  let password = $state("");
  let repeated = $state("");
  let result = $state<SyncResult | null>(null);
  let note = $state("");
  const server = $derived(app.hosts.find((h) => h.id === app.sync?.hostId));

  async function turnOn(mode: SyncSetup["mode"]) {
    note = "";
    if (password.length < 8) return void (note = "Use at least 8 characters");
    if (mode === "create" && password !== repeated) return void (note = "The passwords do not match");
    result = await sync.run(false, { hostId: target, password, mode });
    if (result !== "done") return;
    password = repeated = "";
    result = null;
    app.say("Sync is on");
  }

  const restart = () => {
    result = null;
    repeated = note = "";
  };

  async function off() {
    try {
      await sync.off();
    } catch (e) {
      app.say(String(e));
    }
  }

  const when = (time: number) => {
    const date = new Date(time);
    const clock = date.toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" });
    return date.toDateString() === new Date().toDateString() ? `today at ${clock}` : `${date.toLocaleDateString()} at ${clock}`;
  };
</script>

<section>
  <h2>Sync</h2>
  {#if app.sync}
    <p class="muted">Hosts, passwords, SSH keys, groups and known hosts are the same on all devices that sync through <strong>{server?.label ?? "a deleted host"}</strong>.</p>
    <p role="status">{sync.running ? `${sync.progress}…` : `Last synced ${when(app.sync.last)}`}</p>
    {#if sync.error && !sync.running}<p class="error" role="alert">{sync.error}</p>{/if}
    <div class="row">
      <button class="btn" disabled={sync.running} onclick={() => sync.run(false)}>Sync now</button>
      <button class="btn" disabled={sync.running} onclick={off}>Turn off</button>
    </div>
  {:else if !app.hosts.length}
    <p class="muted">Keeps hosts, passwords, SSH keys and groups the same on all your devices, through one of your own servers. Add that server to Hosts first.</p>
  {:else}
    <p class="muted">Keeps hosts, passwords, SSH keys and groups the same on all your devices, through one of your own servers. The file there is encrypted with the sync password. Choose the same server and password on every device.</p>
    <form class="stack" onsubmit={(e) => { e.preventDefault(); void turnOn(result === "missing" ? "create" : "join"); }}>
      <label class="field">
        Server
        <select value={target} disabled={sync.running} onchange={(e) => { chosen = e.currentTarget.value; restart(); }}>
          {#each app.sorted as h (h.id)}<option value={h.id}>{h.label} ({h.username}@{h.address})</option>{/each}
        </select>
      </label>
      <label class="field">Sync password<input type="password" autocomplete="new-password" disabled={sync.running} bind:value={password} oninput={() => result === "wrongPassword" && restart()} /></label>
      {#if result === "missing"}
        <p>There is no synced data on this server yet. Repeat the password to start with the data from this device. Keep the password: it cannot be recovered.</p>
        <label class="field">Repeat the password<input type="password" autocomplete="new-password" disabled={sync.running} bind:value={repeated} /></label>
      {/if}
      {#if note || (sync.error && !sync.running)}<p class="error" role="alert">{note || sync.error}</p>{/if}
      {#if result === "wrongPassword"}<p class="error" role="alert">This server has synced data with another password.</p>{/if}
      <div class="row">
        <button class="btn primary" disabled={sync.running || !password}>{sync.running ? `${sync.progress}…` : result === "missing" ? "Start syncing" : "Turn on"}</button>
      </div>
    </form>
    {#if result === "wrongPassword" && !sync.running}
      <Confirm
        label="Replace synced data"
        confirm="Forgot it? The data on the server will be replaced with the data from this device, under the password typed above. Other devices keep theirs and join again with the new password."
        onconfirm={() => turnOn("replace")}
      />
    {/if}
  {/if}
</section>

{#if sync.question}
  <div class="overlay">
    {#key sync.question}<Question question={sync.question} onreply={(r) => sync.reply(r.accept, r.values, r.save)} />{/key}
  </div>
{/if}

<style>
  section { display: grid; gap: 10px; max-width: 560px; margin: 0 0 30px; }
  p { font-size: 13.5px; }
  .overlay { position: fixed; inset: 0; z-index: 10; display: grid; place-items: center; padding: 16px; background: var(--scrim); }
</style>
