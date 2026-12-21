<script lang="ts">
  // What lies over a tab that is not connected: a question, progress or an error.
  import Icon from "./Icon.svelte";
  import Question from "./Question.svelte";
  import type { Question as Q, Reply } from "./api.ts";
  import { app, isLocal, type Tab } from "./state.svelte.ts";

  let { tab, question, status, error, onreply, onretry }: {
    tab: Tab;
    question: Q | null;
    status: string;
    error: string;
    onreply: (r: Reply) => void;
    onretry: () => void;
  } = $props();
</script>

{#if question || status || error}
  <div class="cover">
    {#if question}
      {#key question}<Question {question} {onreply} />{/key}
    {:else if status}
      <div class="connecting stack">
        <div class="row">
          <span class="tile"><Icon name={tab.kind === "files" ? "folder" : "hosts"} /></span>
          <div class="card-text"><strong class="ellipsis">{tab.host.label}</strong><span class="sub mono ellipsis">{isLocal(tab.host) ? "This device" : `${tab.host.username}@${tab.host.address}:${tab.host.port}`}</span></div>
        </div>
        <span class="track"></span>
        <p class="muted" role="status">{status}…</p>
        <button class="btn" onclick={() => app.closeTab(tab.id)}>Cancel</button>
      </div>
    {:else}
      <div class="stack failed" role="alert">
        <h2>{tab.host.label}</h2>
        <p>{error}</p>
        <div class="row">
          <button class="btn primary" onclick={onretry}>{isLocal(tab.host) ? "Start again" : "Reconnect"}</button>
          <button class="btn" onclick={() => app.closeTab(tab.id)}>Close</button>
        </div>
      </div>
    {/if}
  </div>
{/if}

<style>
  .cover { position: absolute; inset: 0; z-index: 5; display: grid; place-items: center; padding: 16px; background: var(--scrim); }
  .failed { width: min(440px, 100%); }
  .connecting { width: min(380px, 100%); padding: 20px; border-radius: 14px; background: var(--surface); }
  .track { position: relative; overflow: hidden; height: 4px; border-radius: 2px; background: var(--line); }
  .track::after { content: ""; position: absolute; inset: 0 60% 0 0; border-radius: 2px; background: linear-gradient(90deg, var(--fill), var(--pink)); animation: go 1.1s ease-in-out infinite alternate; }
  @keyframes go { to { transform: translateX(150%); } }
</style>
