<script lang="ts">
  /** The screen saver's layers over the page. How the mixer itself looks
   *  meanwhile is in saver.css, by `data-saver` on <html>. */
  import { onMount } from "svelte";
  import { mixer } from "../lib/state/mixer.svelte";
  import { ui } from "../lib/state/ui.svelte";
  import { SHADE_WIDTH, shadeAt, shift, standbyLight } from "../lib/utils/saver";
  import { saver } from "./saver.svelte";

  /** A sheet or panel is over the mixer: that is only dimmed. */
  let { covered }: { covered: boolean } = $props();

  const root = document.documentElement;
  const page = document.getElementById("app")!;
  onMount(() => saver.watch());

  let look = $derived(!saver.running ? null : covered ? "dim" : saver.settings.look);

  let black = $state(false);
  $effect(() => {
    if (look !== "standby") {
      if (look) root.dataset.saver = look;
      else delete root.dataset.saver;
      return;
    }
    black = true;
    const timer = setTimeout(() => {
      root.dataset.saver = "standby";
      saver.standby = true;
      black = false;
    }, 550);
    return () => {
      clearTimeout(timer);
      black = saver.standby = false;
      delete root.dataset.saver;
    };
  });

  let now = $state(new Date());
  let shade = $state(0);
  $effect(() => {
    if (!look) return;
    let minute = -1;
    const step = () => {
      const [x, y] = shift(Date.now());
      const to = `translate(${x}px, ${y}px)`;
      if (page.style.transform !== to) page.style.transform = to;
      if (look === "shade") shade = shadeAt(Date.now());
      const time = new Date();
      if (time.getMinutes() !== minute) now = time;
      minute = time.getMinutes();
    };
    step();
    const timer = setInterval(step, look === "shade" ? 250 : 1000);
    return () => {
      clearInterval(timer);
      page.style.transform = "";
    };
  });

  let mics = $derived(mixer.strips.filter((s) => s.kind === "hardware"));
  let muted = $derived(mics.length > 0 && mics.every((s) => s.mute));

  /** The first tap only wakes. No click may follow it either. */
  function catchTaps(el: HTMLElement) {
    const wake = (e: Event) => {
      if (e.cancelable) e.preventDefault();
      saver.wake();
    };
    el.addEventListener("touchstart", wake, { passive: false });
    el.addEventListener("pointerdown", wake);
  }
</script>

{#if saver.standby}
  <div class="clock">
    <span>{now.toLocaleDateString([], { weekday: "short", day: "numeric", month: "short" })}</span>
    <b>{now.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}</b>
    <span class:muted>{muted ? "MICS MUTED" : mixer.profileName}</span>
  </div>
{/if}
<div
  class="layer veil {look ?? ''}"
  class:black
  style:opacity={saver.standby ? 1 - standbyLight(saver.settings.light, ui.theme) : null}
></div>
{#if look === "shade"}
  <div class="layer clip"><div class="shade" style:width="{SHADE_WIDTH * 100}%" style:left="{shade * 100}%"></div></div>
{/if}
{#if saver.shield}<div class="layer taps" use:catchTaps></div>{/if}

<style>
  /* Larger than the page, which moves by a few pixels. */
  .layer {
    position: fixed;
    top: -10px;
    right: -10px;
    bottom: -10px;
    left: -10px;
    z-index: 90;
    pointer-events: none;
  }
  .taps {
    pointer-events: auto;
    touch-action: none;
  }
  .veil {
    background: #000;
    opacity: 0;
    transition: opacity 0.25s;
  }
  .veil.dim {
    opacity: 0.55;
    transition-duration: 2s;
  }
  .veil.focus,
  .veil.shade {
    opacity: 0.12;
    transition-duration: 2s;
  }
  .veil.standby {
    transition-duration: 1.2s;
  }
  .veil.black {
    opacity: 1;
    transition-duration: 0.5s;
  }
  .clip {
    overflow: hidden;
  }
  .clip .shade {
    position: absolute;
    top: 0;
    bottom: 0;
    background: linear-gradient(90deg, transparent, rgba(0, 0, 0, 0.62) 35%, rgba(0, 0, 0, 0.62) 65%, transparent);
    animation: come 2s;
  }
  @keyframes come {
    from {
      opacity: 0;
    }
  }
  .clock {
    position: absolute;
    top: 0;
    left: 0;
    right: 0;
    height: 48px;
    display: flex;
    align-items: center;
    padding: 0 max(4px, env(safe-area-inset-right)) 0 max(4px, env(safe-area-inset-left));
    color: var(--accent);
    font: 500 15px/1 var(--ui);
    text-shadow: 0 0 8px var(--accent);
  }
  .clock b {
    flex: none;
    font-size: 40px;
    font-weight: 500;
    letter-spacing: 0.02em;
  }
  .clock span {
    flex: 1;
    min-width: 0;
    padding: 12px 10px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .clock span:last-child {
    text-align: right;
  }
  .clock .muted {
    color: var(--mute);
    text-shadow: 0 0 8px var(--mute);
  }
</style>
