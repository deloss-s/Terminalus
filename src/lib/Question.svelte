<script lang="ts">
  import type { Question, Reply } from "./api.ts";
  let { question, onreply }: { question: Question; onreply: (r: Reply) => void } = $props();

  let values = $state<string[]>([]);
  let save = $state(false);
  const focus = (node: HTMLElement, on: boolean) => {
    if (on) node.focus();
  };
</script>

<form
  class="card stack"
  onsubmit={(e) => {
    e.preventDefault();
    onreply({ accept: true, values: question.type === "ask" ? question.fields.map((_, i) => values[i] ?? "") : [], save });
  }}
>
  {#if question.type === "hostKey"}
    {#if question.previous}
      <h2 class="error">Ключ сервера изменился</h2>
      <p>
        {question.address}:{question.port} предъявил не тот ключ, что раньше. Так бывает после переустановки
        сервера, но это может быть и подмена. Если вы ничего не меняли, не подключайтесь.
      </p>
      <p class="muted">Был<br /><span class="mono copyable">{question.previous}</span></p>
      <p class="muted">Стал<br /><span class="mono copyable">{question.fingerprint}</span></p>
    {:else}
      <h2>Новый сервер</h2>
      <p>Вы впервые подключаетесь к {question.address}:{question.port}. Сверьте отпечаток ключа, если он вам известен.</p>
      <p class="muted">{question.algorithm}<br /><span class="mono copyable">{question.fingerprint}</span></p>
    {/if}
  {:else}
    <h2>{question.title}</h2>
    {#if question.note}<p class="muted">{question.note}</p>{/if}
    {#each question.fields as field, i}
      <label class="field">
        {field.label}
        <input type={field.secret ? "password" : "text"} autocomplete="off" autocapitalize="off" bind:value={values[i]} use:focus={i === 0} />
      </label>
    {/each}
    {#if question.canSave}
      <label class="check"><input type="checkbox" bind:checked={save} /> Сохранить пароль</label>
    {/if}
  {/if}
  <div class="row">
    <button type="submit" class="btn {question.type === 'hostKey' && question.previous ? 'danger' : 'primary'}">
      {question.type === "ask" ? "Войти" : question.previous ? "Доверять новому ключу" : "Доверять и подключиться"}
    </button>
    <button type="button" class="btn" onclick={() => onreply({ accept: false })}>Отмена</button>
  </div>
</form>

<style>
  .card { width: min(440px, 100%); max-height: 100%; overflow-y: auto; padding: 20px; border-radius: 14px; background: var(--surface); border: 1px solid var(--line); }
</style>
