<script lang="ts">
  /** One channel: what is needed all the time. Everything else is in its sheet
   *  (tap the name); an upright phone has room for the routes as well. */
  import type { BusState, MeterKey, StripState } from "../lib/types";
  import type { Target } from "../lib/ipc";
  import { viewport } from "../lib/state/viewport.svelte";
  import { mixer } from "../lib/state/mixer.svelte";
  import { dynActive } from "../lib/utils/dynamics";
  import GlowMeter from "./GlowMeter.svelte";
  import { saver } from "./saver.svelte";
  import Meter from "../components/Meter.svelte";
  import StripDisplay from "../components/StripDisplay.svelte";
  import Scale from "../components/Scale.svelte";
  import Fader from "../components/Fader.svelte";
  import DbReadout from "../components/DbReadout.svelte";
  import MuteSoloButtons from "../components/MuteSoloButtons.svelte";
  import RoutingToggleGroup from "../components/RoutingToggleGroup.svelte";

  interface Props {
    strip?: StripState;
    bus?: BusState;
    hue: number;
    onopen: () => void;
  }
  let { strip, bus, hue, onopen }: Props = $props();

  let channel = $derived((strip ?? bus)!);
  // Fixed for this instance: the list is keyed by id.
  // svelte-ignore state_referenced_locally
  const key: MeterKey = strip ? `s:${strip.id}` : `b:${bus!.id}`;
  // svelte-ignore state_referenced_locally
  const target: Target = strip ? { strip: strip.id } : { bus: bus!.id };
  /** Low screens (a phone on its side) leave out what would shrink the fader:
   *  the theme's VU meter or spectrum. The level meter shows the same signal. */
  let tall = $derived(viewport.tall);
  let processed = $derived(strip ? strip.eq.enabled || dynActive(strip) : bus!.eq.enabled);

  /** Set a long name smaller, down to 70 %, before it is cut off. */
  function fit(el: HTMLElement, _name: string) {
    let gone = false;
    const size = () => {
      if (gone) return;
      el.style.fontSize = "";
      const full = parseFloat(getComputedStyle(el).fontSize);
      // Letters do not shrink evenly in every font, so measure each step.
      for (let k = 0.95; k >= 0.69 && el.scrollWidth > el.clientWidth; k -= 0.05) {
        el.style.fontSize = `${full * k}px`;
      }
    };
    const watch = new ResizeObserver(size);
    watch.observe(el);
    // The theme's font may arrive later than its first text.
    void document.fonts.ready.then(size);
    document.fonts.addEventListener("loadingdone", size);
    return {
      update: size,
      destroy() {
        gone = true;
        watch.disconnect();
        document.fonts.removeEventListener("loadingdone", size);
      },
    };
  }
</script>

<div class="strip" data-meter={key} style:--hue={hue} class:offline={!channel.online}>
  <button class="head" aria-label="{channel.label}: EQ, routing and more" onclick={onopen}>
    <span class="nrow">
      {#if bus && tall}<span class="busid">{bus.id}</span>{/if}
      <span class="name" use:fit={channel.label}>{channel.label}</span>
    </span>
    <span class="more" class:processed>{#if processed}<i></i>{/if}{#if bus && !tall}<b>{bus.id}</b>{/if}EDIT</span>
  </button>
  {#if tall}<StripDisplay {key} />{/if}
  <div class="mf">
    <div class="level">
      <Meter {key} {hue} />
      {#if saver.standby}<GlowMeter {key} />{/if}
    </div>
    <div class="ticks"><Scale /></div>
    <Fader
      value={channel.gainDb}
      onchange={(db) => mixer.setGain(target, db)}
      onstart={() => mixer.beginGainDrag(target)}
      onend={() => mixer.endGainDrag(target)}
    />
  </div>
  <DbReadout value={channel.gainDb} />
  {#if strip}
    <div class="upright">
      <RoutingToggleGroup routes={strip.routes} ontoggle={(b, on) => mixer.setRoute(strip!.id, b, on)} />
    </div>
  {/if}
  {#if strip}
    <MuteSoloButtons
      mute={strip.mute}
      onmute={(on) => mixer.setMute(target, on)}
      solo={strip.solo}
      onsolo={(on) => mixer.setSolo(strip!.id, on)}
    />
  {:else}
    <MuteSoloButtons mute={channel.mute} onmute={(on) => mixer.setMute(target, on)} />
  {/if}
</div>

<style>
  .strip {
    flex: 1 0 76px;
    width: 76px;
    max-width: 150px;
    margin: 0 3px;
    padding: 5px;
    display: flex;
    flex-direction: column;
    background: var(--bg-2);
    border: 1px solid var(--border-0);
    border-radius: 4px;
    box-shadow: inset 0 1px 0 var(--hl-top);
  }
  .offline {
    opacity: 0.45;
  }
  .head {
    flex: none;
    display: block;
    width: 100%;
    text-align: left;
  }
  .nrow {
    display: flex;
    align-items: center;
    min-width: 0;
  }
  .busid {
    flex: none;
    margin-right: 4px;
    font: 600 11px var(--mono);
    color: var(--accent);
  }
  .name {
    flex: 1;
    min-width: 0;
    font-size: 13px;
    font-weight: 600;
    line-height: 18px;
    color: var(--text-1);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .more {
    display: flex;
    align-items: center;
    justify-content: center;
    height: 22px;
    margin: 4px 0 6px;
    font: 600 10px var(--mono);
    letter-spacing: 0.06em;
    color: var(--text-2);
    background: var(--bg-3);
    border: 1px solid var(--border-0);
    border-radius: 3px;
  }
  .more i {
    width: 6px;
    height: 6px;
    margin-right: 5px;
    border-radius: 50%;
    background: var(--accent);
  }
  .more b {
    margin-right: 6px;
    color: var(--accent);
  }
  .more.processed {
    color: var(--accent);
  }
  .mf {
    flex: 1;
    min-height: 0;
    display: flex;
    justify-content: center;
    padding: 8px 0;
  }
  .level {
    position: relative;
    flex: none;
    height: 100%;
  }
  .mf :global(.fader) {
    margin-left: 5px;
  }
  .ticks {
    display: none;
    height: 100%;
    margin-left: 4px;
  }
  .upright {
    display: none;
    margin: 6px 0;
  }
  @media (min-height: 520px) {
    .strip {
      flex-basis: 112px;
      width: 112px;
      padding: 8px;
    }
    .ticks,
    .upright {
      display: block;
    }
  }
</style>
