<script lang="ts">
  /** The level in the standby look: two slim bars of light in the channel's
   *  colour. Painted once with their glow, each frame only copies them up to
   *  the level. Lies over the normal meter, in its place. */
  import { onMount } from "svelte";
  import type { MeterKey } from "../lib/types";
  import { getMeter, markDirty, registerRenderer } from "../lib/state/meters";

  let { key }: { key: MeterKey } = $props();
  let canvas: HTMLCanvasElement;

  const W = 36;
  const BAR = 3;
  /** Left edges of the two bars. */
  const X = [14, 19];
  const TOP = 6;

  onMount(() => {
    const dpr = window.devicePixelRatio || 1;
    const ctx = canvas.getContext("2d")!;
    const lit = document.createElement("canvas");
    const state = getMeter(key);

    const paint = () => {
      const h = canvas.clientHeight;
      canvas.width = lit.width = Math.round(W * dpr);
      canvas.height = lit.height = Math.max(1, Math.round(h * dpr));
      const g = lit.getContext("2d")!;
      g.scale(dpr, dpr);
      g.fillStyle = g.shadowColor = getComputedStyle(canvas).getPropertyValue("--accent").trim();
      g.shadowBlur = 8 * dpr;
      for (const x of X) g.fillRect(x, TOP, BAR, h - TOP);
      markDirty(key);
    };
    paint();
    const ro = new ResizeObserver(paint);
    ro.observe(canvas);

    const off = registerRenderer(key, () => {
      const { width: w, height: h } = canvas;
      const y = (db: number) => Math.round(h - Math.max(0, Math.min(1, (db + 60) / 60)) * (h - TOP * dpr));
      ctx.clearRect(0, 0, w, h);
      for (let ch = 0; ch < 2; ch++) {
        const half = (ch * w) / 2;
        const top = y(state.peak[ch]!);
        if (top < h) ctx.drawImage(lit, half, top, w / 2, h - top, half, top, w / 2, h - top);
        const hold = y(state.hold[ch]!);
        const line = [X[ch]! * dpr, hold, BAR * dpr, 2 * dpr] as const;
        if (hold < top) ctx.drawImage(lit, ...line, ...line);
      }
    });
    return () => {
      off();
      ro.disconnect();
    };
  });
</script>

<canvas class="glowmeter" bind:this={canvas} aria-hidden="true"></canvas>

<style>
  canvas {
    position: absolute;
    top: 0;
    left: 50%;
    width: 36px;
    height: 100%;
    margin-left: -18px;
    pointer-events: none;
  }
</style>
