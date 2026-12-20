<script lang="ts">
  import Icon from "../lib/Icon.svelte";
  import KeyForm from "./KeyForm.svelte";
  import KeyDetails from "./KeyDetails.svelte";
  import { app } from "../lib/state.svelte.ts";
  import { hostCount } from "../lib/format.ts";

  let { panel = $bindable() }: { panel: string | null } = $props();
  const selected = $derived(app.keys.find((k) => k.id === panel));
  const uses = (id: string) => app.hosts.filter((h) => h.keyId === id).length;
</script>

<div class="page" class:split={panel}>
  <div class="main">
    <header>
      <h1>Keys</h1>
      <button class="btn" onclick={() => (panel = "import")}>Import</button>
      <button class="btn primary" onclick={() => (panel = "generate")}><Icon name="plus" />Generate</button>
    </header>
    {#if app.keys.length}
      <ul class="cards">
        {#each app.keys as key (key.id)}
          <li class="card-item" class:selected={key.id === panel}>
            <button class="card-main" onclick={() => (panel = key.id)}>
              <span class="tile"><Icon name="keys" /></span>
              <span class="card-text">
                <strong class="ellipsis">{key.name}</strong>
                <span class="sub ellipsis">{key.kind}{uses(key.id) ? `, ${hostCount(uses(key.id))}` : ""}</span>
              </span>
            </button>
          </li>
        {/each}
      </ul>
    {:else if app.loaded}
      <div class="empty">
        <h2>No keys yet</h2>
        <p class="muted">Generate a new pair or add an existing private key: paste its text or choose a file.</p>
        <div class="row">
          <button class="btn" onclick={() => (panel = "generate")}>Generate key</button>
          <button class="btn" onclick={() => (panel = "import")}>Import</button>
        </div>
      </div>
    {/if}
  </div>
  {#if panel === "generate" || panel === "import"}
    {#key panel}<KeyForm mode={panel} onclose={(id) => (panel = id ?? null)} />{/key}
  {:else if selected}
    {#key selected.id}<KeyDetails key={selected} onclose={() => (panel = null)} />{/key}
  {/if}
</div>
