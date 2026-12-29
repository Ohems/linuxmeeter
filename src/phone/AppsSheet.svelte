<script lang="ts">
  import { mixer } from "../lib/state/mixer.svelte";
  import { ui } from "../lib/state/ui.svelte";
  import { appRows, stripOption } from "../lib/utils/appRoutes";
  import Sheet from "./Sheet.svelte";

  let strips = $derived(mixer.strips.filter((s) => s.kind === "virtual"));
  let rows = $derived(appRows(mixer.apps, strips));
</script>

<Sheet title="App routing: {ui.settings.sharedAppRules ? 'all profiles' : mixer.profileName}" close={() => (ui.appsOpen = false)}>
  {#each rows as { app, similar, missing, mismatch } (app.name)}
    <div class="app-row" class:closed={!app.playing}>
      <strong>{similar ? JSON.stringify(app.name) : app.name}</strong>
      <small>
        {app.playing ? (app.targets.length ? `plays on ${app.targets.join(", ")}` : "open, no output") : "closed"}
        {#if mismatch && !missing}<span class="warn">· {app.onStrip} of {app.streams} on the saved strip</span>{/if}
      </small>
      <div class="choice">
        <select
          class="field"
          aria-label="Strip for {app.name}"
          value={app.strip === null ? "" : String(app.strip)}
          onchange={(e) => mixer.setAppStrip(app.name, e.currentTarget.value === "" ? null : Number(e.currentTarget.value))}
        >
          <option value="">No rule</option>
          {#if missing}<option disabled value={String(app.strip)}>Missing #{app.strip}</option>{/if}
          {#each strips.filter((s) => !missing || s.id !== app.strip) as s (s.id)}
            <option value={String(s.id)}>{stripOption(s, strips)}</option>
          {/each}
        </select>
        {#if mismatch && !missing}
          <button class="btn" onclick={() => mixer.setAppStrip(app.name, app.strip)}>Reapply</button>
        {/if}
      </div>
    </div>
  {:else}
    <p>Play audio on the computer to see programs here.</p>
  {/each}
</Sheet>

<style>
  .app-row {
    min-width: 0;
    padding: 10px 12px;
    background: var(--bg-2);
    border: 1px solid var(--border-0);
    border-left: 3px solid var(--accent);
    border-radius: 4px;
  }
  .closed {
    border-left-color: var(--border-1);
  }
  strong {
    display: block;
    font-size: 15px;
    overflow-wrap: break-word;
    word-break: break-word;
  }
  small,
  p {
    font-size: 12px;
    line-height: 1.4;
    color: var(--text-2);
  }
  .warn {
    color: #f8aa62;
  }
  .choice {
    display: flex;
    margin-top: 8px;
  }
  .choice .btn {
    flex: none;
    width: auto;
    margin-left: 8px;
  }
</style>
