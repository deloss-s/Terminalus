<script lang="ts">
  // Opened by "+" in the tab bar: choose a server, then a terminal or its files.
  import Icon from "./Icon.svelte";
  import { parseTarget } from "./address.ts";
  import { app, isAndroid, LOCAL, type TabKind } from "./state.svelte.ts";
  import type { Host } from "./api.ts";

  let { onclose }: { onclose: () => void } = $props();
  let query = $state("");

  const q = $derived(query.trim().toLowerCase());
  const target = $derived(parseTarget(query));
  const hosts = $derived(
    app.sorted.filter((h) => !q || `${h.label} ${h.username}@${h.address} ${h.group}`.toLowerCase().includes(q)),
  );
  // As on the Hosts page, but folded groups are open here.
  const sections = $derived(app.groups.map((name) => ({ name, hosts: hosts.filter((h) => h.group === name) })).filter((s) => s.hosts.length));
  const grouped = $derived(app.groups.some(Boolean));

  function open(host: Host, kind: TabKind) {
    onclose();
    app.connect(host, kind);
  }
  function openTyped(kind: TabKind) {
    onclose();
    app.connectTo(target!, kind);
  }
  function submit(e: SubmitEvent) {
    e.preventDefault();
    if (hosts.length) open(hosts[0], "terminal");
    else if (target) openTyped("terminal");
  }
  // On a phone the keyboard would cover the list.
  const focus = (node: HTMLInputElement) => {
    if (!isAndroid) node.focus();
  };
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && onclose()} />

{#snippet buttons(name: string, go: (kind: TabKind) => void)}
  <button class="btn" aria-label="Terminal on {name}" onclick={() => go("terminal")}><Icon name="terminal" size={17} />Terminal</button>
  <button class="btn" aria-label="SFTP on {name}" onclick={() => go("files")}><Icon name="folder" size={17} />SFTP</button>
{/snippet}

<div class="shade">
  <button class="behind" aria-label="Close" tabindex="-1" onclick={onclose}></button>
  <div class="picker" role="dialog" aria-label="New tab">
    <form onsubmit={submit}>
      <Icon name="search" size={18} />
      <input placeholder="Find a host or type user@address" aria-label="Find a host" bind:value={query} use:focus autocapitalize="off" autocomplete="off" spellcheck="false" />
      <button type="button" class="icon-btn" aria-label="Close" onclick={onclose}><Icon name="close" size={18} /></button>
    </form>
    <ul>
      {#if !q || "local this device".includes(q)}
        <li>
          <span class="card-text">
            <strong class="ellipsis">Local</strong>
            <span class="sub ellipsis">A shell on this device</span>
          </span>
          <button class="btn" aria-label="Local terminal" onclick={() => open(LOCAL, "terminal")}><Icon name="terminal" size={17} />Terminal</button>
        </li>
      {/if}
      {#each sections as part (part.name)}
        {#if grouped}<li class="group" style="--c: {app.groupColor(part.name)}"><span class="dot"></span><h3 class="ellipsis">{part.name || "No group"}</h3></li>{/if}
        {#each part.hosts as host (host.id)}
          <li>
            <span class="card-text">
              <strong class="ellipsis">{host.label}</strong>
              <span class="sub ellipsis">{host.username}@{host.address}</span>
            </span>
            {@render buttons(host.label, (kind) => open(host, kind))}
          </li>
        {/each}
      {/each}
      {#if target && !hosts.length}
        <li>
          <span class="card-text">
            <strong class="ellipsis">{target.username}@{target.address}</strong>
            <span class="sub ellipsis">New host, will be saved</span>
          </span>
          {@render buttons(target.address, openTyped)}
        </li>
      {:else if !hosts.length}
        <li class="muted">{q ? `Nothing found for "${query}".` : "No servers yet. Type user@address."}</li>
      {/if}
    </ul>
  </div>
</div>

<style>
  .shade { position: absolute; inset: 0; z-index: 8; display: flex; justify-content: center; align-items: flex-start; padding: 10px; background: var(--scrim); }
  .behind { position: absolute; inset: 0; cursor: default; }
  .picker { position: relative; display: flex; flex-direction: column; width: min(560px, 100%); max-height: 100%; border-radius: 14px; background: var(--surface); box-shadow: 0 0 0 1px var(--line); overflow: hidden; }
  form { flex: none; display: flex; align-items: center; gap: 10px; padding: 4px 4px 4px 14px; border-bottom: 1px solid var(--line); color: var(--muted); }
  input { border: 0; background: none; padding: 0; min-height: 40px; }
  ul { list-style: none; margin: 0; padding: 6px; overflow-y: auto; }
  li { display: flex; align-items: center; gap: 6px; min-height: 50px; padding: 4px 4px 4px 10px; border-radius: 10px; }
  li:not(.group):hover { background: var(--bg); }
  .group { gap: 9px; min-height: 32px; padding-top: 8px; color: var(--muted); }
  .group h3 { margin: 0; font-size: 13px; font-weight: 600; }
  .dot { flex: none; width: 8px; height: 8px; border-radius: 50%; background: var(--c); }
  .btn { min-height: 36px; padding: 0 11px; gap: 6px; font-size: 13.5px; }
  .btn:hover { background: var(--fill); color: var(--on-accent); }
</style>
