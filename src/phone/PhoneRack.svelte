<script lang="ts">
  import type { BusId } from "../lib/types";
  import { mixer } from "../lib/state/mixer.svelte";
  import { ui } from "../lib/state/ui.svelte";
  import { channelHue, themeOf } from "../lib/themes";
  import RackGlow from "../components/RackGlow.svelte";
  import PhoneStrip from "./PhoneStrip.svelte";

  interface Props {
    onopen: (target: { strip: number } | { bus: BusId }) => void;
    glow: boolean;
  }
  let { onopen, glow }: Props = $props();

  // In the window's order: microphones, virtual inputs, buses.
  let strips = $derived([
    ...mixer.strips.filter((s) => s.kind === "hardware"),
    ...mixer.strips.filter((s) => s.kind === "virtual"),
  ]);
  let count = $derived(strips.length + mixer.buses.length);
</script>

<main class="rack">
  <div class="slide">
    {#if glow && themeOf(ui.theme).glow}
      {#key count}<RackGlow />{/key}
    {/if}
    <div class="striprow">
      {#each strips as strip, i (strip.id)}
        <PhoneStrip {strip} hue={channelHue(i, count)} onopen={() => onopen({ strip: strip.id })} />
      {/each}
    </div>
    <div class="striprow busgroup">
      {#each mixer.buses as bus, i (bus.id)}
        <PhoneStrip {bus} hue={channelHue(strips.length + i, count)} onopen={() => onopen({ bus: bus.id })} />
      {/each}
    </div>
  </div>
</main>

<style>
  .rack {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow-x: auto;
    overflow-y: hidden;
    -webkit-overflow-scrolling: touch;
    background: var(--bg-1);
  }
  /* As wide as the channels, at least as wide as the screen. */
  .slide {
    position: relative;
    height: 100%;
    min-width: 100%;
    display: inline-flex;
    padding: 6px 3px;
    padding-bottom: max(6px, env(safe-area-inset-bottom));
    padding-left: max(3px, env(safe-area-inset-left));
    padding-right: max(3px, env(safe-area-inset-right));
  }
  .striprow {
    position: relative;
    flex: 1 0 auto;
    display: flex;
    align-items: stretch;
  }
  .busgroup {
    margin-left: 8px;
  }
  /* A small phone on its side, with the browser's bars around the page. */
  @media (max-height: 295px) {
    .rack {
      overflow-y: auto;
    }
    .slide {
      min-height: 250px;
    }
  }
</style>
