<script lang="ts">
  import Icon from "../lib/Icon.svelte";
  import KeyForm from "./KeyForm.svelte";
  import KeyDetails from "./KeyDetails.svelte";
  import { app } from "../lib/state.svelte.ts";

  let { panel = $bindable() }: { panel: string | null } = $props();
  const selected = $derived(app.keys.find((k) => k.id === panel));
  const uses = (id: string) => app.hosts.filter((h) => h.keyId === id).length;
</script>

<div class="page" class:split={panel}>
  <div class="main">
    <header>
      <h1>Ключи</h1>
      <button class="btn" onclick={() => (panel = "import")}>Импортировать</button>
      <button class="btn primary" onclick={() => (panel = "generate")}><Icon name="plus" />Создать</button>
    </header>
    {#if app.keys.length}
      <ul class="cards">
        {#each app.keys as key (key.id)}
          <li class="card-item" class:selected={key.id === panel}>
            <button class="card-main" onclick={() => (panel = key.id)}>
              <span class="tile"><Icon name="keys" /></span>
              <span class="card-text">
                <strong class="ellipsis">{key.name}</strong>
                <span class="sub ellipsis">{key.kind}{uses(key.id) ? `, хостов: ${uses(key.id)}` : ""}</span>
              </span>
            </button>
          </li>
        {/each}
      </ul>
    {:else if app.loaded}
      <div class="empty">
        <h2>Ключей пока нет</h2>
        <p class="muted">Создайте новую пару или добавьте существующий приватный ключ: вставьте текст или выберите файл.</p>
        <div class="row">
          <button class="btn" onclick={() => (panel = "generate")}>Создать ключ</button>
          <button class="btn" onclick={() => (panel = "import")}>Импортировать</button>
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
