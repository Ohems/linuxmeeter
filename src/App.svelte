<script lang="ts">
  import { onMount } from "svelte";
  import { mixer } from "./lib/state/mixer.svelte";
  import { ui } from "./lib/state/ui.svelte";
  import { update } from "./lib/state/update.svelte";
  import TopBar from "./components/TopBar.svelte";
  import StripRack from "./components/StripRack.svelte";
  import AppsPanel from "./components/AppsPanel.svelte";
  import EqPanel from "./components/EqPanel.svelte";
  import DynPanel from "./components/DynPanel.svelte";
  import SettingsPanel from "./components/SettingsPanel.svelte";
  import FxPanel from "./components/FxPanel.svelte";
  import ClockBanner from "./components/ClockBanner.svelte";
  import UpdateBanner from "./components/UpdateBanner.svelte";

  onMount(() => {
    void mixer.init();
    const offs = [ui.init(), update.init()];
    return () => offs.forEach((off) => off());
  });

  let eqStrip = $derived(ui.eqStrip !== null ? mixer.strip(ui.eqStrip) : undefined);
  let eqBus = $derived(ui.eqBus !== null ? mixer.bus(ui.eqBus) : undefined);
  let dynStrip = $derived(ui.dynStrip !== null ? mixer.strip(ui.dynStrip) : undefined);
</script>

<div class="app">
  <TopBar />
  <UpdateBanner />
  <ClockBanner />
  {#if mixer.ready}
    <!-- Meters read their colours and sizes once, so a new theme rebuilds them. -->
    {#key ui.theme}
      <StripRack />
    {/key}
  {:else}
    <main class="loading">connecting…</main>
  {/if}
</div>
{#if eqStrip}
  <EqPanel strip={eqStrip} />
{:else if eqBus}
  <EqPanel bus={eqBus} />
{/if}
{#if dynStrip}
  <DynPanel strip={dynStrip} />
{/if}
{#if ui.settingsOpen}
  <SettingsPanel />
{/if}
{#if ui.appsOpen}
  <AppsPanel />
{/if}
{#if ui.fxOpen}
  <FxPanel />
{/if}

<style>
  .app {
    height: 100%;
    display: flex;
    flex-direction: column;
  }
  .loading {
    flex: 1;
    display: flex;
    align-items: center;
    justify-content: center;
    background: var(--bg-1);
    color: var(--text-3);
    font: 500 11px var(--mono);
    letter-spacing: 0.08em;
  }
</style>
