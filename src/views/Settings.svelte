<script lang="ts">
  import Icon from "../lib/Icon.svelte";
  import BackupSection from "../lib/BackupSection.svelte";
  import SyncSection from "../lib/SyncSection.svelte";
  import { api } from "../lib/api.ts";
  import { app } from "../lib/state.svelte.ts";
  import { copy } from "../lib/clipboard.ts";
  import { fonts } from "../lib/fonts.ts";
  import { isLight, schemes, type Scheme } from "../lib/palette.ts";
  import { version } from "../../src-tauri/tauri.conf.json";

  const light = schemes.filter((s) => isLight(s.theme.background!));
  const dark = schemes.filter((s) => !light.includes(s));
  const terminalSchemes = $derived([...schemes, { id: "auto", name: "Same as the app", theme: app.scheme.theme }]);
  const known = (list: Scheme[], id: string) => (list.find((s) => s.id === id) ?? list[0]).id;
  const p = $derived(app.palette);

  const themes = [
    { id: "auto", label: "Auto" },
    { id: "light", label: "Light" },
    { id: "dark", label: "Dark" },
  ] as const;

  async function forget(address: string, port: number) {
    try {
      await api.forgetKnown(address, port);
      await app.refresh();
      app.say(`${address} forgotten. Its key will be checked again when you connect`);
    } catch (e) {
      app.say(String(e));
    }
  }
</script>

{#snippet choice(title: string, name: string, list: Scheme[], chosen: string, pick: (id: string) => void)}
  <fieldset class="schemes">
    <legend class="muted">{title}</legend>
    {#each list as s (s.id)}
      <label class:on={chosen === s.id} style:background={s.theme.background} style:color={s.theme.foreground}>
        <input type="radio" {name} value={s.id} checked={chosen === s.id} onchange={() => pick(s.id)} />
        <span class="ellipsis">{s.name}</span>
        <span class="dots">{#each [s.theme.red, s.theme.yellow, s.theme.green, s.theme.cyan, s.theme.blue, s.theme.magenta] as c}<i style:background={c}></i>{/each}</span>
      </label>
    {/each}
  </fieldset>
{/snippet}

<div class="page">
  <div class="main">
    <header><h1>Settings</h1><span class="muted copyable">Version {version}</span></header>

    <SyncSection />
    <BackupSection />

    <section class="wide">
      <h2>App theme</h2>
      <div class="segments" role="radiogroup" aria-label="App theme">
        {#each themes as t}
          <label class:on={app.settings.theme === t.id}>
            <input type="radio" name="theme" value={t.id} checked={app.settings.theme === t.id} onchange={() => app.set({ theme: t.id })} />
            {t.label}
          </label>
        {/each}
      </div>
      <p class="muted">{app.settings.theme === "auto" ? "Auto follows the system and switches between the two themes below." : "Only the app's windows and lists. The terminal has its own theme."}</p>
      {#if app.settings.theme !== "dark"}{@render choice("Light theme", "light", light, known(light, app.settings.lightTheme), (id) => app.set({ lightTheme: id }))}{/if}
      {#if app.settings.theme !== "light"}{@render choice("Dark theme", "dark", dark, known(dark, app.settings.darkTheme), (id) => app.set({ darkTheme: id }))}{/if}
    </section>

    <section class="wide">
      <h2>Terminal</h2>
      <div class="sample" aria-hidden="true" style:background={p.background} style:color={p.foreground}
        style:font-family={`"${app.fontFamily}", monospace`} style:font-size="{app.fontSize}px">
        <div><span style:background={p.blue} style:color={p.background}>{" \uf31b nas "}</span><span style:color={p.blue} style:background={p.magenta}>{"\ue0b0"}</span><span style:background={p.magenta} style:color={p.background}>{" \uf07c ~/docker "}</span><span style:color={p.magenta} style:background={p.green}>{"\ue0b0"}</span><span style:background={p.green} style:color={p.background}>{" \ue0a0 main "}</span><span style:color={p.green}>{"\ue0b0"}</span> ls -l</div>
        <div><span style:color={p.yellow}>drwxr-xr-x</span> <span style:color={p.blue}>{"\uf07b"} data</span>{"  "}<span style:color={p.green}>{"\uf489"} deploy.sh</span></div>
        <div><span style:color={p.yellow}>-rw-r--r--</span> <span style:color={p.cyan}>{"\uf308"} compose.yml</span>{"  "}<span style:color={p.red}>{"\uf023"} .env</span></div>
        <div><span style:color={p.brightBlack}># 0O 1lI</span> <span style:background={p.cursor}>&nbsp;</span></div>
      </div>
      <div class="pair">
        <label class="field">
          Font
          <select value={fonts.find((f) => f.family === app.fontFamily)!.id} onchange={(e) => app.set({ font: e.currentTarget.value })}>
            {#each fonts as f (f.id)}<option value={f.id}>{f.name}</option>{/each}
          </select>
        </label>
        <div class="field" role="group" aria-label="Font size">
          Size
          <div class="size">
            <button class="icon-btn" aria-label="Smaller" disabled={app.fontSize <= 8} onclick={() => app.zoom(-1)}><Icon name="minus" size={18} /></button>
            <span role="status">{app.fontSize}</span>
            <button class="icon-btn" aria-label="Larger" disabled={app.fontSize >= 28} onclick={() => app.zoom(1)}><Icon name="plus" size={18} /></button>
          </div>
        </div>
      </div>
      <p class="muted">All fonts are Nerd Fonts with icons and Powerline symbols.</p>
      {@render choice("Theme, the same in a light and a dark app", "terminal", terminalSchemes, known(terminalSchemes, app.settings.terminalTheme), (id) => app.set({ terminalTheme: id }))}
    </section>

    <section class="wide">
      <h2>Known hosts</h2>
      <p class="muted">Servers you trusted on first connection. If a server's key changes, the app warns you.</p>
      {#if app.known.length}
        <div>
          {#each app.known as k (`${k.address}:${k.port}`)}
            <div class="known">
              <div>
                <strong class="ellipsis">{k.address}{k.port === 22 ? "" : `:${k.port}`}</strong>
                <span class="mono muted copyable">{k.algorithm} {k.fingerprint}</span>
              </div>
              <button class="icon-btn" aria-label="Forget {k.address}" title="Forget" onclick={() => forget(k.address, k.port)}><Icon name="trash" /></button>
            </div>
          {/each}
        </div>
      {:else}
        <p>None yet.</p>
      {/if}
    </section>

    <section>
      <h2>Data folder</h2>
      <p class="muted">Hosts, SSH keys, known hosts and settings are stored here. Anyone with a copy of this folder can read your passwords and keys.</p>
      <div class="folder">
        <span class="mono copyable">{app.folder}</span>
        <button class="icon-btn" aria-label="Copy path" title="Copy path" onclick={() => copy(app.folder)}><Icon name="copy" size={18} /></button>
      </div>
    </section>
  </div>
</div>

<style>
  fieldset, section { display: grid; gap: 10px; max-width: 560px; margin: 0 0 30px; padding: 0; border: 0; min-width: 0; }
  legend { padding: 0; margin-bottom: 10px; }
  p { font-size: 13.5px; }
  .segments { display: flex; gap: 4px; width: min(340px, 100%); padding: 4px; border-radius: 12px; background: var(--deep); }
  .segments label { position: relative; flex: 1; display: grid; place-items: center; min-height: 40px; border-radius: 9px; color: var(--muted); font-weight: 550; cursor: pointer; }
  .segments label.on { background: var(--surface); color: var(--text); box-shadow: 0 0 0 1px var(--line); }
  .segments label:focus-within:has(:focus-visible) { outline: 2px solid var(--accent); }
  .segments input { position: absolute; inset: 0; width: 100%; height: 100%; margin: 0; opacity: 0; cursor: pointer; }
  .wide { max-width: 760px; gap: 14px; }
  .sample { padding: 14px 16px; border-radius: 12px; border: 1px solid var(--line); line-height: 1.35; overflow: hidden; }
  .sample div { white-space: pre; }
  .pair { display: grid; grid-template-columns: minmax(0, 1fr) auto; gap: 12px; }
  .field { display: grid; gap: 6px; font-size: 13px; color: var(--muted); }
  .size { display: flex; align-items: center; border: 1px solid var(--line); border-radius: 10px; background: var(--deep); color: var(--text); }
  .size span { min-width: 30px; text-align: center; font-size: 15px; }
  .size .icon-btn { height: 40px; }
  .size .icon-btn:disabled { opacity: 0.35; }
  .schemes { max-width: none; margin: 0; grid-template-columns: repeat(auto-fill, minmax(165px, 1fr)); }
  .schemes legend { font-size: 13px; font-weight: 400; }
  .schemes label { position: relative; display: grid; gap: 9px; padding: 12px 14px; border-radius: 12px; box-shadow: inset 0 0 0 1px var(--line); font-size: 14px; font-weight: 550; cursor: pointer; }
  .schemes label.on { box-shadow: 0 0 0 2px var(--bg), 0 0 0 4px var(--accent); }
  .schemes label:has(:focus-visible) { outline: 2px solid var(--accent); outline-offset: 5px; }
  .schemes input { position: absolute; inset: 0; width: 100%; height: 100%; margin: 0; opacity: 0; cursor: pointer; }
  .dots { display: flex; gap: 5px; }
  .dots i { width: 13px; height: 13px; border-radius: 50%; }
  .known { display: flex; align-items: center; gap: 12px; padding: 8px 0; border-bottom: 1px solid var(--line); }
  .known div { flex: 1; min-width: 0; display: grid; gap: 2px; }
  .folder { display: flex; align-items: center; gap: 8px; padding: 4px 4px 4px 14px; border-radius: 10px; background: var(--deep); }
  .folder span { flex: 1; min-width: 0; }
</style>
