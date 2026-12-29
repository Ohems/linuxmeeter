<script lang="ts">
  import { mixer } from "../lib/state/mixer.svelte";
  import { ui } from "../lib/state/ui.svelte";
  import { appRows, filterRows, filters, stripOption, type AppFilter } from "../lib/utils/appRoutes";
  import ToolDialog from "./ToolDialog.svelte";
  import ToolIcon from "./ToolIcon.svelte";

  let query = $state("");
  let filter = $state<AppFilter>("All");
  let strips = $derived(mixer.strips.filter((s) => s.kind === "virtual"));
  let rows = $derived(appRows(mixer.apps, strips));
  let found = $derived(filterRows(rows, query, "All"));
  let visible = $derived(found.filter((r) => r.matches[filter]));
</script>

<ToolDialog title="App routing" context={ui.settings.sharedAppRules ? "All profiles" : mixer.profileName} icon="apps" close={() => ui.appsOpen = false}>
  <div class="toolbar">
    <label class="search">
      <ToolIcon name="search" />
      <input class="tool-input" data-initial type="search" aria-label="Find an app or output"
        placeholder="Find an app or output" bind:value={query} />
    </label>
    <div class="filters" role="group" aria-label="Filter apps">
      {#each filters as item}
        <button class="tool-btn" aria-pressed={filter === item} onclick={() => filter = item}
          title={item === "Shared" ? "Multiple streams or similar names" : item}>
          {item}<span>{found.filter((r) => r.matches[item]).length}</span>
        </button>
      {/each}
    </div>
  </div>
  <p class="hint">One rule per exact app name, {ui.settings.sharedAppRules ? "for all profiles" : "saved in this profile"}. Picking a strip moves all matching streams.</p>
  <div class="row headings"><span>Application</span><span>Current output</span><span>Saved strip</span></div>
  <!-- Keep the filters in place while narrowing a long list. -->
  <div class="list" style:--rows={Math.max(1, Math.min(8, rows.length))}>
    {#each visible as { app, similar, missing, mismatch }, i (app.name)}
      {#if !app.playing && visible[i - 1]?.app.playing}<h3>Closed apps</h3>{/if}
      <div class="row" class:offline={!app.playing}>
        <div class="identity">
          <strong title={app.name}>{similar ? JSON.stringify(app.name) : app.name}</strong>
          <small>{!app.playing ? "Closed" : !app.streams ? "Open" : app.streams === 1 ? "1 stream" : app.streams + " streams"}
            {similar ? " · Similar name" : ""}</small>
        </div>
        <div class="output">
          {#each app.targets as target}
            <span>{target}</span>
          {:else}
            {#if app.playing || !missing}
              <span>{app.playing ? "No linked output" : "Applies on open"}</span>
            {/if}
          {/each}
          {#if missing}<small class="warn">Saved strip missing</small>
          {:else if mismatch}<small class="warn">{app.onStrip} of {app.streams} on saved strip</small>{/if}
        </div>
        <select class="tool-input" class:saved={app.strip !== null && !missing}
          aria-label="Saved strip for {app.name}" value={app.strip === null ? "" : String(app.strip)}
          onchange={(e) => mixer.setAppStrip(app.name, e.currentTarget.value === "" ? null : Number(e.currentTarget.value))}>
          <option value="">No rule</option>
          {#if missing}<option disabled value={String(app.strip)}>Missing #{app.strip}</option>{/if}
          {#each strips.filter((s) => !missing || s.id !== app.strip) as s (s.id)}
            <option value={String(s.id)}>{stripOption(s, strips)}</option>
          {/each}
        </select>
        {#if mismatch && !missing}
          <button class="tool-btn" aria-label="Reapply rule for {app.name}"
            title="Move all open streams back to the saved strip"
            onclick={() => mixer.setAppStrip(app.name, app.strip)}>Reapply</button>
        {:else if app.strip !== null}
          <button class="clear" aria-label="Clear rule for {app.name}" title="Remove this rule"
            onclick={() => mixer.setAppStrip(app.name, null)}>Clear</button>
        {/if}
      </div>
    {:else}
      <div class="empty">{!rows.length ? "Play audio to see apps here." : "No matching apps."}
        {#if query || filter !== "All"}
          <button class="tool-btn" onclick={() => { query = ""; filter = "All"; }}>Show all</button>
        {/if}
      </div>
    {/each}
  </div>
  <p class="foot">{filter === "Shared" || visible.some((r) => r.similar)
    ? "Shared shows multiple streams and similar names. Differences in case or spacing create separate rules."
    : "Other audio controls can move a stream. Reapply restores the rule now. No rule clears the preference."}</p>
</ToolDialog>

<style>
  .toolbar, .filters, .search, .empty { display: flex; align-items: center; gap: 5px; }
  .toolbar { gap: 12px; padding: 14px 16px 8px; }
  .search { position: relative; flex: 1; min-width: 0; color: var(--text-2); }
  .search :global(svg) { position: absolute; left: 8px; }
  input { padding-left: 30px; }
  .filters span { font: 10px var(--mono); opacity: .85; }
  p, .empty { color: var(--text-2); font-size: 12px; margin: 0; line-height: 1.5; }
  .hint { padding: 0 16px 12px; }
  .foot { border-top: 1px solid var(--border-1); padding: 10px 16px; }
  .list { overflow: auto; min-height: 0; height: min(57vh, calc(var(--rows) * 62px + 28px)); scrollbar-gutter: stable; }
  .row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr) 155px 69px;
    gap: 12px;
    align-items: center;
    padding: 10px 16px;
    font-size: 12px;
    border-bottom: 1px solid var(--border-0);
  }
  .row:last-child { border-bottom: 0; }
  .row:not(.headings):hover { background: var(--bg-3); }
  .headings, h3 { background: var(--bg-1); padding: 7px 16px; font-size: 10px; text-transform: uppercase; letter-spacing: .08em; color: var(--text-2); margin: 0; }
  .identity, .output { overflow-wrap: anywhere; }
  .identity { border-left: 2px solid var(--accent); padding-left: 9px; }
  strong { white-space: pre-wrap; }
  .offline .identity { border-color: var(--border-1); }
  small, .output span { display: block; }
  small { font-size: 11px; color: var(--text-2); margin-top: 3px; }
  .warn { color: #f8aa62; }
  .saved { color: var(--accent); }
  .clear, .offline { color: var(--text-2); }
  .clear { height: 26px; font-size: 11px; }
  .clear:hover { color: var(--text-1); background: var(--bg-4); }
  .empty { padding: 30px; gap: 12px; justify-content: center; }
</style>
