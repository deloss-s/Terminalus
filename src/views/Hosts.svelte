<script lang="ts">
  import Icon from "../lib/Icon.svelte";
  import HostForm from "./HostForm.svelte";
  import { app } from "../lib/state.svelte.ts";
  import type { Host } from "../lib/api.ts";
  import { parseTarget } from "../lib/address.ts";
  import { dragging } from "../lib/drag.ts";

  let { editing = $bindable(), arranging = $bindable() }: {
    editing: Host | "new" | null;
    /** Hosts and groups can be dragged; only then, or a finger moves them by accident. */
    arranging: boolean;
  } = $props();
  let query = $state("");
  const rows = $derived(app.settings.hostRows);

  const q = $derived(query.trim().toLowerCase());
  const target = $derived(parseTarget(query));
  const hosts = $derived(
    app.sorted.filter((h) => !q || `${h.label} ${h.username}@${h.address} ${h.group}`.toLowerCase().includes(q)),
  );
  const sections = $derived.by(() => {
    const list = app.groups.map((name) => ({ name, hosts: hosts.filter((h) => h.group === name) })).filter((s) => s.hosts.length);
    // Somewhere to drop a host that should leave its group.
    if (held?.host && !app.groups.includes("")) list.push({ name: "", hosts: [] });
    return list;
  });
  // A search looks into folded groups too.
  const folded = (name: string) => !q && app.settings.collapsed.includes(name);
  const toggle = (name: string) => {
    const rest = app.settings.collapsed.filter((g) => g !== name && app.groups.includes(g));
    app.set({ collapsed: folded(name) ? rest : [...rest, name] });
  };
  const online = (h: Host) => app.tabs.some((t) => t.host.id === h.id && t.state === "open");

  function arrange() {
    // All the hosts have to be there, and an open form would put the old group back.
    [arranging, query, editing] = [true, "", null];
  }

  // --- Dragging hosts and groups ---
  type Held = { host?: Host; group: string; label: string; x: number; y: number };
  type Drop = { group: string; host?: Host; after: boolean; /** The neighbour is beside, not above or below. */ beside?: boolean };
  let held = $state<Held | null>(null);
  let drop = $state<Drop | null>(null);
  const byId = (id?: string) => app.hosts.find((h) => h.id === id);
  const section = (e?: Element | null) => e?.closest<HTMLElement>("[data-group]");

  const drag = dragging({
    start(target, x, y) {
      if (!arranging) return false;
      const group = section(target)?.dataset.group;
      const host = byId(target.closest<HTMLElement>("[data-host]")?.dataset.host);
      if (group === undefined || !(host || target.closest(".group"))) return false;
      held = { host, group, label: host?.label ?? (group || "No group"), x, y };
      return true;
    },
    move(x, y) {
      if (!held) return;
      [held.x, held.y] = [x, y];
      const under = document.elementFromPoint(x, y);
      const part = section(under);
      if (!part) return; // in a gap: keep the last place
      const group = part.dataset.group!;
      const middle = (r: DOMRect, beside: boolean) => (beside ? x > r.left + r.width / 2 : y > r.top + r.height / 2);
      if (!held.host) {
        drop = group === held.group ? null : { group, after: middle(part.getBoundingClientRect(), false) };
        return;
      }
      const card = under!.closest<HTMLElement>("[data-host]");
      const host = byId(card?.dataset.host);
      if (!card || !host) {
        // Between cards nothing changes, the header means the end of the group.
        if (!under!.closest(".cards") || drop?.group !== group) drop = { group, after: true };
        return;
      }
      const beside = card.offsetWidth < card.parentElement!.offsetWidth * 0.7;
      drop = host === held.host ? null : { group, host, after: middle(card.getBoundingClientRect(), beside), beside };
    },
    end(dropped) {
      if (dropped && held && drop) {
        if (held.host) app.moveHost(held.host, drop.group, drop.host, drop.after);
        else app.moveGroup(held.group, drop.group, drop.after);
      }
      held = drop = null;
    },
  });
  const mark = (at: boolean) => at && drop && `mark ${drop.beside ? "beside" : ""} ${drop.after ? "after" : "before"}`;

  function quickConnect(e: SubmitEvent) {
    e.preventDefault();
    if (target) app.connectTo(target);
    else if (hosts.length === 1) return app.connect(hosts[0]);
    else return;
    query = "";
  }
</script>

<div class="page" class:split={editing}>
  <div class="main" class:dragging={held} {@attach drag}>
    {#if arranging}
    <div class="arranging">
      <p>Drag hosts and groups by <Icon name="grip" size={16} /> to arrange them.</p>
      <button class="btn primary" onclick={() => (arranging = false)}>Done</button>
    </div>
    {:else}
    <form class="quick" onsubmit={quickConnect}>
      <label>
        <Icon name="search" size={18} />
        <input placeholder="Find a host or type user@address" aria-label="Search and quick connect" bind:value={query} autocapitalize="off" autocomplete="off" spellcheck="false" />
      </label>
      <button class="btn" disabled={!target && hosts.length !== 1}>Connect</button>
    </form>
    <div class="tools">
      <button class="btn primary" onclick={() => (editing = "new")}><Icon name="plus" />New host</button>
      {#if app.hosts.length}<button class="icon-btn push" aria-label="Arrange" title="Arrange hosts and groups" onclick={arrange}><Icon name="arrange" /></button>{/if}
      <button class="icon-btn" aria-label={rows ? "Show as grid" : "Show as list"} onclick={() => app.set({ hostRows: !rows })}><Icon name={rows ? "grid" : "list"} /></button>
    </div>
    {/if}

    {#each sections as part (part.name)}
      {@const closed = folded(part.name)}
      <section data-group={part.name} class={[held && !held.host && drop?.group === part.name && mark(true), held && !held.host && held.group === part.name && "held"]}>
      <h2 class="group" class:into={held?.host && drop?.group === part.name && !drop.host} style="--c: {app.groupColor(part.name)}">
        <button aria-expanded={!closed} disabled={!!q} onclick={() => toggle(part.name)}>
          <span class="arrow" class:closed><Icon name="down" size={18} /></span>
          <span class="dot"></span>
          <span class="ellipsis">{part.name || "No group"}</span>
          <span class="muted">{part.hosts.length}</span>
          {#if arranging}<span class="grip" data-grip><Icon name="grip" /></span>{/if}
        </button>
      </h2>
      {#if !closed}
      <ul class="cards" class:rows>
        {#each part.hosts as host (host.id)}
          <li data-host={host.id} class={["card-item host", { still: arranging, selected: editing === host, held: held?.host === host }, mark(drop?.host === host)]} style="--c: {app.groupColor(host.group)}">
            <button class="card-main" disabled={arranging} onclick={() => app.connect(host)}>
              <span class="tile" class:live={online(host)}><Icon name="hosts" /></span>
              <span class="card-text">
                <strong class="ellipsis">{host.label}</strong>
                <span class="sub ellipsis">{host.username}@{host.address}{host.port === 22 ? "" : `:${host.port}`}</span>
              </span>
            </button>
            {#if arranging}<span class="grip" data-grip><Icon name="grip" /></span>{:else}
            <div class="do">
              <button class="go" aria-label="Terminal on {host.label}" onclick={() => app.connect(host)}><Icon name="terminal" size={16} /><span>Terminal</span></button>
              <button aria-label="SFTP on {host.label}" onclick={() => app.connect(host, "files")}><Icon name="folder" size={16} /><span>SFTP</span></button>
              <button aria-label="Edit {host.label}" onclick={() => (editing = host)}><Icon name="edit" size={16} /><span>Edit</span></button>
            </div>
            {/if}
          </li>
        {/each}
      </ul>
      {/if}
      </section>
    {/each}
    {#if app.hosts.length && !hosts.length}
      <p class="muted">{target ? "This host is not in the list yet. It will be saved when you connect." : `Nothing found for "${query}".`}</p>
    {:else if app.loaded && !app.hosts.length}
      <div class="empty">
        <h2>No servers yet</h2>
        <p class="muted">Type user@address above, or create a host with a key and a group.</p>
      </div>
    {/if}
  </div>

  {#if editing}
    {#key editing}
      <HostForm host={editing === "new" ? null : editing} onclose={() => (editing = null)} />
    {/key}
  {/if}
</div>
{#if held}<div class="ghost" style:left="{held.x}px" style:top="{held.y}px"><Icon name={held.host ? "hosts" : "list"} size={16} /><span class="ellipsis">{held.label}</span></div>{/if}

<style>
  .host { flex-direction: column; align-items: stretch; }
  .host .card-main { flex: none; min-height: 56px; padding-bottom: 8px; }
  .do { display: flex; gap: 6px; padding: 0 8px 8px; }
  .do button { flex: 1 1 auto; display: flex; align-items: center; justify-content: center; gap: 6px; min-height: 34px; padding: 0 9px; border-radius: 8px; background: var(--raised); font-size: 13px; font-weight: 550; }
  .host:hover .do button { background: var(--bg); }
  .host .do button:hover { background: var(--fill); color: var(--on-accent); }
  .go { color: var(--accent); }
  .host .do .go:hover { color: var(--on-accent); }
  /* As a list: everything on one line. */
  .rows .host { flex-direction: row; align-items: center; }
  .rows .host .card-main { flex: 1; min-height: 50px; padding-block: 5px; }
  .rows .do { padding: 0 8px 0 0; }
  @media (max-width: 679px) {
    .rows .do { gap: 4px; }
    .rows .do button { width: 38px; padding: 0; }
    .rows .do span { display: none; }
  }
  .quick { display: flex; gap: 8px; margin-bottom: 12px; }
  .quick label { position: relative; flex: 1; min-width: 0; color: var(--muted); }
  .quick label :global(svg) { position: absolute; left: 12px; top: 12px; }
  .quick input { padding-left: 38px; }
  .tools { display: flex; margin-bottom: 18px; }
  .push { margin-left: auto; }
  .arranging { position: sticky; top: 0; z-index: 3; display: flex; align-items: center; justify-content: space-between; gap: 12px; margin-bottom: 18px; padding: 8px 8px 8px 16px; border-radius: 12px; background: var(--surface); box-shadow: 0 0 0 1px var(--line); }
  /* Nothing shows through above it while the list scrolls. */
  .arranging::before { content: ""; position: absolute; inset: auto -2px 100%; height: 24px; margin-bottom: 1px; background: var(--bg); }
  .arranging p :global(svg) { vertical-align: -3px; }
  .grip { flex: none; display: grid; place-items: center; width: 48px; align-self: stretch; color: var(--muted); cursor: grab; touch-action: none; }
  .group .grip { margin-left: auto; margin-right: -8px; min-height: 42px; }
  .host.still { flex-direction: row; cursor: grab; }
  .still .card-main { flex: 1; color: inherit; cursor: inherit; }
  .group { margin: 0 0 8px; font-size: 15px; }
  .group button { display: flex; align-items: center; gap: 9px; width: 100%; min-height: 42px; padding: 0 8px; border-radius: 10px; text-align: left; font-weight: 600; }
  .group button:hover:enabled { background: var(--raised); }
  .group button:disabled { cursor: default; }
  .arrow { display: grid; color: var(--muted); transition: transform 0.15s; }
  .arrow.closed { transform: rotate(-90deg); }
  .dot { flex: none; width: 9px; height: 9px; border-radius: 50%; background: var(--c); }
  section { position: relative; }
  .cards { margin-bottom: 18px; }
  .dragging, .dragging :global(button) { cursor: grabbing; }
  .held { opacity: 0.4; }
  .into button { background: var(--raised); box-shadow: inset 0 0 0 2px var(--pink); }
  /* A line where the dragged thing will land. */
  .mark::before { content: ""; position: absolute; z-index: 2; inset: auto 0; height: 3px; border-radius: 2px; background: var(--pink); }
  .mark.before::before { top: -5px; }
  .mark.after::before { bottom: -5px; }
  .rows .mark.before::before { top: -3.5px; }
  .rows .mark.after::before { bottom: -3.5px; }
  .mark.beside::before { inset: 0 auto; width: 3px; height: auto; }
  .mark.beside.before::before { left: -6.5px; }
  .mark.beside.after::before { right: -6.5px; }
</style>
