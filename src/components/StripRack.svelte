<script lang="ts">
  import { mixer } from "../lib/state/mixer.svelte";
  import { fitWindow } from "../lib/window";
  import { windowState } from "../lib/state/window.svelte";
  import InputStrip from "./InputStrip.svelte";
  import BusStrip from "./BusStrip.svelte";
  import RackGlow from "./RackGlow.svelte";
  import AddButton from "./AddButton.svelte";
  import { ui } from "../lib/state/ui.svelte";
  import { channelHue, themeOf } from "../lib/themes";
  import { BUS_IDS, isHardwareBus } from "../lib/types";

  const MAX_STRIPS = 16; // lm_engine::engine::MAX_STRIPS
  let full = $derived(mixer.strips.length >= MAX_STRIPS);
  let freeA = $derived(BUS_IDS.filter((b) => isHardwareBus(b) && !mixer.buses.some((x) => x.id === b)).length);
  let freeB = $derived(BUS_IDS.filter((b) => !isHardwareBus(b) && !mixer.buses.some((x) => x.id === b)).length);

  let hardware = $derived(mixer.strips.filter((s) => s.kind === "hardware"));
  let virtual = $derived(mixer.strips.filter((s) => s.kind === "virtual"));

  let channels = $derived(mixer.strips.length + mixer.buses.length);

  const WINDOW_H = 800;
  let desk: HTMLElement;

  // Tell the window what the strips need whenever the strip/bus population
  // changes; it follows unless the user chose a size.
  $effect(() => {
    void mixer.strips.length;
    void mixer.buses.length;
    if (!desk) return;
    requestAnimationFrame(() => {
      const groups = Array.from(desk.querySelectorAll<HTMLElement>(".group"));
      if (groups.length === 0) return;
      const css = getComputedStyle(desk); // differs between themes
      const width =
        groups.reduce((sum, g) => sum + g.offsetWidth, 0) +
        parseFloat(css.columnGap) * (groups.length - 1) +
        parseFloat(css.paddingLeft) +
        parseFloat(css.paddingRight);
      void fitWindow(width, WINDOW_H);
    });
  });
</script>

<main class="rack">
 <div class="desk" class:centered={!windowState.fitted} bind:this={desk}>
  {#if themeOf(ui.theme).glow}<RackGlow />{/if}
  <section class="group">
    <div class="grouplabel">
      Hardware
      <AddButton title="Add a hardware input (microphone, line in)" disabled={full} onadd={() => mixer.addStrip("hardware")} />
    </div>
    <div class="striprow">
      {#each hardware as strip, i (strip.id)}
        <InputStrip {strip} hue={channelHue(i, channels)} />
      {/each}
    </div>
  </section>

  <section class="group">
    <div class="grouplabel">
      Virtual
      <AddButton title="Add a virtual input (a device programs can play into)" disabled={full} onadd={() => mixer.addStrip("virtual")} />
    </div>
    <div class="striprow">
      {#each virtual as strip, i (strip.id)}
        <InputStrip {strip} hue={channelHue(hardware.length + i, channels)} />
      {/each}
    </div>
  </section>

  <section class="group busgroup">
    <div class="grouplabel">
      Buses
      <AddButton
        title="Add a bus"
        disabled={freeA + freeB === 0}
        choices={[
          { label: freeA ? "Hardware output (A)" : "Hardware output (A) — all 4 in use", disabled: !freeA, onpick: () => mixer.addBus(true) },
          { label: freeB ? "Virtual microphone (B)" : "Virtual microphone (B) — all 3 in use", disabled: !freeB, onpick: () => mixer.addBus(false) },
        ]}
      />
    </div>
    <div class="striprow">
      {#each mixer.buses as bus, i (bus.id)}
        <BusStrip {bus} hue={channelHue(mixer.strips.length + i, channels)} />
      {/each}
    </div>
  </section>
 </div>
</main>

<style>
  .rack {
    flex: 1;
    background: var(--bg-1);
    min-height: 0;
    overflow: auto;
  }
  /* The window's outer 5 px resize it. Keep half of each bar inside that. */
  .rack::-webkit-scrollbar {
    width: 12px;
    height: 12px;
  }
  .rack::-webkit-scrollbar-thumb {
    border: 0 solid transparent;
    border-right-width: 6px;
    background-clip: padding-box;
  }
  .rack::-webkit-scrollbar-thumb:horizontal {
    border-width: 0 0 6px;
  }
  .desk {
    position: relative;
    display: flex;
    align-items: stretch;
    width: max-content;
    min-width: 100%;
    min-height: 100%;
    gap: 16px;
    padding: 16px;
    box-sizing: border-box;
  }
  /* In a size the user chose, the spare room goes to both sides. */
  .desk.centered {
    justify-content: center;
  }
  .group {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 8px;
    flex: none;
    contain: layout paint style;
  }
  .grouplabel {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 16px;
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--text-2);
    padding-left: 2px;
  }
  .striprow {
    display: flex;
    align-items: stretch;
    gap: 8px;
    flex: 1;
  }
</style>
