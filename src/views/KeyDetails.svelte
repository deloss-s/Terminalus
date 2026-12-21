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
  /** The private key, only while the user asked to see it. */
  let shown = $state("");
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
      app.say("Saved");
    });

  const install = () =>
    attempt(async () => {
      installed = false;
      progress = "Connecting";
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
      app.say(`${rest.label} now uses this key`);
    });

  onDestroy(() => job && api.close(job));
</script>

<aside class="panel">
  <div class="head">
    <h2 class="ellipsis">{key.name}</h2>
    <button class="icon-btn" aria-label="Close" onclick={onclose}><Icon name="close" /></button>
  </div>
  <div class="stack">
    {#if error}<p class="error" role="alert">{error}</p>{/if}

    <p class="muted small">{key.kind}, created {new Date(key.created * 1000).toLocaleDateString()}<br /><span class="mono copyable">{key.fingerprint}</span></p>

    <section class="stack first">
      <h2>Public key</h2>
      <p class="muted small">Goes on servers, into ~/.ssh/authorized_keys. Safe to share.</p>
      <pre class="mono copyable">{key.public}</pre>
      <button class="btn" onclick={() => copy(key.public, "Public key copied")}><Icon name="copy" size={18} />Copy public key</button>
    </section>

    <section class="stack">
      <h2>Private key</h2>
      <p class="muted small">Stays with you: whoever has it can sign in to your servers.</p>
      {#if shown}
        <pre class="mono copyable">{shown}</pre>
      {/if}
      <label class="field">Passphrase for the copy (optional)<input type="password" bind:value={passphrase} autocomplete="new-password" oninput={() => (shown = "")} /></label>
      <div class="row">
        <button class="btn" onclick={() => attempt(async () => (shown = shown ? "" : await api.exportKey(key.id, passphrase)))}>{shown ? "Hide" : "Show"}</button>
        <button class="btn" onclick={() => attempt(async () => copy(await api.exportKey(key.id, passphrase), "Private key copied"))}><Icon name="copy" size={18} />Copy private key</button>
        {#if !isAndroid}
          <button class="btn" onclick={() => attempt(async () => app.say(`Saved: ${await api.exportKeyFile(key.id, passphrase)}`))}>Save to Downloads</button>
        {/if}
      </div>
    </section>

    {#if app.hosts.length}
      <section class="stack">
        <h2>Install on a server</h2>
        <p class="muted small">Adds the public key to ~/.ssh/authorized_keys on the chosen host.</p>
        <select bind:value={target} aria-label="Host" onchange={() => (installed = false)}>
          {#each app.hosts as h (h.id)}<option value={h.id}>{h.label} ({h.username}@{h.address})</option>{/each}
        </select>
        {#if installed}
          <p class="ok">Key installed.</p>
          {#if host && host.keyId !== key.id}<button class="btn" onclick={use}>Use this key for {host.label}</button>{/if}
        {:else}
          <button class="btn" disabled={!!progress} onclick={install}>{progress ? `${progress}…` : "Install"}</button>
        {/if}
      </section>
    {/if}

    <section class="stack">
      <h2>Name and comment</h2>
      <label class="field">Name<input bind:value={name} autocomplete="off" /></label>
      <label class="field">Comment<input bind:value={comment} autocapitalize="off" autocomplete="off" /></label>
      <button class="btn" disabled={!changed} onclick={save}>Save</button>
    </section>

    <Confirm
      label="Delete key"
      confirm="The key cannot be recovered. Hosts that use it will be left without a key."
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
  section.first { border-top: 0; padding-top: 0; margin-top: 0; }
  section { border-top: 1px solid var(--line); padding-top: 18px; margin-top: 6px; }
  pre { margin: 0; padding: 12px; border-radius: 10px; background: var(--deep); white-space: pre-wrap; max-height: 170px; overflow-y: auto; }
  .small { font-size: 13px; }
  .ok { color: var(--ok); }
  .overlay { position: fixed; inset: 0; z-index: 10; display: grid; place-items: center; padding: 16px; background: var(--scrim); }
</style>
