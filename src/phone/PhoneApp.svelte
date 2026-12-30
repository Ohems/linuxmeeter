<script lang="ts">
  import { onMount } from "svelte";
  import { mixer } from "../lib/state/mixer.svelte";
  import { ui } from "../lib/state/ui.svelte";
  import { onLink, type LinkState } from "../lib/phoneIpc";
  import { setMaxFps } from "../lib/state/meters";
  import type { BusId } from "../lib/types";
  import EqPanel from "../components/EqPanel.svelte";
  import DynPanel from "../components/DynPanel.svelte";
  import PhoneBar from "./PhoneBar.svelte";
  import PhoneRack from "./PhoneRack.svelte";
  import ChannelSheet from "./ChannelSheet.svelte";
  import AppsSheet from "./AppsSheet.svelte";
  import Saver from "./Saver.svelte";
  import SettingsSheet from "./SettingsSheet.svelte";
  import { LEGACY } from "./compat";
  import { FROM_HOME_SCREEN, IOS, linkManifest, openUnder, reachable } from "./address";

  let link = $state<LinkState>("connecting");
  /** The computer's own name, once this phone is known to find it. */
  let name = $state<string | null>(null);
  /** Channel whose sheet is open. */
  let open = $state<{ strip: number } | { bus: BusId } | null>(null);

  onMount(() => {
    if (LEGACY) setMaxFps(15);
    linkManifest();
    void mixer.init();
    const offs = [ui.init(), onLink((l) => {
      link = l.state;
      const { localName } = l;
      if (!localName || localName === location.hostname || name === localName || FROM_HOME_SCREEN) return;
      void reachable(localName).then((ok) => {
        if (!ok) return;
        // iPhones always know such names, so the home screen may as well get
        // the address that lasts. Elsewhere it is offered in the settings.
        if (IOS) openUnder(localName);
        else name = localName;
      });
    })];
    return () => offs.forEach((off) => off());
  });

  let strip = $derived(open && "strip" in open ? mixer.strip(open.strip) : undefined);
  let bus = $derived(open && "bus" in open ? mixer.bus(open.bus) : undefined);
  let eqStrip = $derived(ui.eqStrip !== null ? mixer.strip(ui.eqStrip) : undefined);
  let eqBus = $derived(ui.eqBus !== null ? mixer.bus(ui.eqBus) : undefined);
  let dynStrip = $derived(ui.dynStrip !== null ? mixer.strip(ui.dynStrip) : undefined);
</script>

<div class="app phone">
  <PhoneBar />
  {#if link === "lost"}
    <div class="lost" role="status">
      No connection to the computer, trying again… Is linuxmeeter running, with the phone remote on? After NEW CODE, scan
      the new code.
    </div>
  {/if}
  {#if mixer.ready}
    {#key ui.theme}
      <PhoneRack onopen={(t) => (open = t)} glow={!LEGACY} />
    {/key}
  {:else}
    <main class="loading">connecting…</main>
  {/if}
  <!-- In here for the theme's font. -->
  <Saver covered={!!(strip || bus || eqStrip || eqBus || dynStrip) || ui.settingsOpen || ui.appsOpen} />
</div>
<!-- Drawn with the theme's colours when they open, so a new theme rebuilds them. -->
{#key ui.theme}
  {#if strip || bus}
    <ChannelSheet {strip} {bus} close={() => (open = null)} />
  {/if}
  {#if eqStrip}
    <EqPanel strip={eqStrip} />
  {:else if eqBus}
    <EqPanel bus={eqBus} />
  {/if}
  {#if dynStrip}
    <DynPanel strip={dynStrip} />
  {/if}
{/key}
{#if ui.settingsOpen}
  <SettingsSheet {name} />
{/if}
{#if ui.appsOpen}
  <AppsSheet />
{/if}

<style>
  .app {
    height: 100%;
    display: flex;
    flex-direction: column;
  }
  .lost {
    flex: none;
    padding: 8px 12px;
    font-size: 13px;
    line-height: 1.35;
    color: #fff;
    background: #a8262b;
  }
  .loading {
    flex: 1;
    display: flex;
    align-items: center;
    justify-content: center;
    background: var(--bg-1);
    color: var(--text-2);
    font: 500 13px var(--mono);
  }
</style>
