<script lang="ts">
  import Icon from "../lib/Icon.svelte";
  import { api } from "../lib/api.ts";
  import { app } from "../lib/state.svelte.ts";

  async function forget(address: string, port: number) {
    try {
      await api.forgetKnown(address, port);
      await app.refresh();
      app.say(`${address} забыт, при входе ключ проверится заново`);
    } catch (e) {
      app.say(String(e));
    }
  }
</script>

<div class="page">
  <div class="main">
    <header><h1>Доверенные серверы</h1></header>
    {#each app.known as k (`${k.address}:${k.port}`)}
      <div class="item">
        <div class="text">
          <strong class="ellipsis">{k.address}{k.port === 22 ? "" : `:${k.port}`}</strong>
          <span class="mono muted copyable">{k.algorithm} {k.fingerprint}</span>
        </div>
        <button class="icon-btn" aria-label="Забыть {k.address}" title="Забыть" onclick={() => forget(k.address, k.port)}><Icon name="trash" /></button>
      </div>
    {:else}
      <div class="empty"><p class="muted">Здесь появятся ключи серверов, которым вы доверились при первом подключении. Если ключ изменится, приложение предупредит.</p></div>
    {/each}
  </div>
</div>

<style>
  .item { display: flex; align-items: center; gap: 12px; padding: 10px 0; border-bottom: 1px solid var(--line); max-width: 860px; }
  .text { flex: 1; min-width: 0; display: grid; gap: 2px; }
</style>
