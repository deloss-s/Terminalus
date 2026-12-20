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
      <h2 class="error">The server's key has changed</h2>
      <p>
        {question.address}:{question.port} presented a different key than before. This happens when a server is
        reinstalled, but it can also be an attack. If you changed nothing, do not connect.
      </p>
      <p class="muted">Before<br /><span class="mono copyable">{question.previous}</span></p>
      <p class="muted">Now<br /><span class="mono copyable">{question.fingerprint}</span></p>
    {:else}
      <h2>New server</h2>
      <p>This is your first connection to {question.address}:{question.port}. Compare the key fingerprint if you know it.</p>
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
      <label class="check"><input type="checkbox" bind:checked={save} /> Save password</label>
    {/if}
  {/if}
  <div class="row">
    <button type="submit" class="btn {question.type === 'hostKey' && question.previous ? 'danger' : 'primary'}">
      {question.type === "ask" ? "Sign in" : question.previous ? "Trust the new key" : "Trust and connect"}
    </button>
    <button type="button" class="btn" onclick={() => onreply({ accept: false })}>Cancel</button>
  </div>
</form>

<style>
  .card { width: min(440px, 100%); max-height: 100%; overflow-y: auto; padding: 20px; border-radius: 14px; background: var(--surface); border: 1px solid var(--line); }
</style>
