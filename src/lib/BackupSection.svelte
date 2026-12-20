<script lang="ts">
  import { api, type LocalFile } from "./api.ts";
  import { app } from "./state.svelte.ts";

  let mode = $state<"export" | "import" | null>(null);
  let file = $state<LocalFile | null>(null);
  let password = $state("");
  let repeated = $state("");
  let error = $state("");
  let busy = $state(false);

  function open(to: typeof mode) {
    mode = to;
    password = repeated = error = "";
  }

  async function attempt(action: () => Promise<unknown>) {
    error = "";
    busy = true;
    try {
      await action();
    } catch (e) {
      error = String(e);
    }
    busy = false;
  }

  const choose = () =>
    attempt(async () => {
      open(null);
      [file = null] = await api.pickFiles();
      if (file) open("import");
    });

  const save = () =>
    attempt(async () => {
      if (password.length < 8) throw "Use at least 8 characters";
      if (password !== repeated) throw "The passwords do not match";
      const now = new Date();
      const date = [now.getFullYear(), now.getMonth() + 1, now.getDate()].map((n) => String(n).padStart(2, "0")).join("-");
      if (!(await api.exportData(password, `terminalus-${date}.tlus`))) return;
      open(null);
      app.say("Exported");
    });

  const count = (n: number, what: string) => `${n} ${what}${n === 1 ? "" : "s"}`;
  const load = () =>
    attempt(async () => {
      const added = await api.importData(file!.source, password);
      await app.refresh();
      await app.loadOrder();
      open(null);
      app.say(added.hosts || added.keys ? `Added ${count(added.hosts, "host")} and ${count(added.keys, "key")}` : "Imported, there was nothing new to add");
    });
</script>

<section>
  <h2>Export and import</h2>
  <p class="muted">All hosts, groups, passwords, SSH keys and known hosts in one encrypted file. Importing adds to what is here and deletes nothing.</p>
  {#if mode}
    <form class="stack" onsubmit={(e) => { e.preventDefault(); void (mode === "export" ? save() : load()); }}>
      {#if mode === "import"}<p class="ellipsis">{file?.name}</p>{/if}
      <label class="field">{mode === "export" ? "Password for the file" : "Password of the file"}<input type="password" autocomplete="off" disabled={busy} bind:value={password} {@attach (node) => node.focus()} /></label>
      {#if mode === "export"}
        <label class="field">Repeat the password<input type="password" autocomplete="off" disabled={busy} bind:value={repeated} /></label>
        <p class="muted">You will need it to import the file. It cannot be recovered.</p>
      {/if}
      {#if error}<p class="error" role="alert">{error}</p>{/if}
      <div class="row">
        <button class="btn primary" disabled={busy || !password}>{mode === "export" ? "Export" : "Import"}</button>
        <button type="button" class="btn" disabled={busy} onclick={() => open(null)}>Cancel</button>
      </div>
    </form>
  {:else}
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    <div class="row">
      <button class="btn" disabled={busy} onclick={() => open("export")}>Export…</button>
      <button class="btn" disabled={busy} onclick={choose}>Import…</button>
    </div>
  {/if}
</section>

<style>
  section { display: grid; gap: 10px; max-width: 560px; margin: 0 0 30px; }
  p { font-size: 13.5px; }
</style>
