<script lang="ts">
  /** A labelled slider for fingers (phone page). Drag anywhere on it; swiping
   *  up or down scrolls the page and leaves the value alone. */
  import { vdrag } from "../lib/utils/vdrag";

  interface Props {
    label: string;
    min: number;
    max: number;
    value: number;
    text: string;
    /** Even travel per octave / ratio (min must be > 0). */
    log?: boolean;
    /** A double tap goes back to this. */
    defaultValue?: number;
    onchange: (v: number) => void;
  }
  let { label, min, max, value, text, log = false, defaultValue, onchange }: Props = $props();
  const toT = (v: number) => Math.max(0, Math.min(1, log ? Math.log(v / min) / Math.log(max / min) : (v - min) / (max - min)));
  const fromT = (t: number) => (log ? min * Math.pow(max / min, t) : min + (max - min) * t);
  const THUMB = 28;
  let width = $state(200);
</script>

<div class="slider">
  <span class="slabel">{label}</span>
  <div
    class="sbody"
    role="slider"
    tabindex="0"
    aria-label={label}
    aria-valuemin={min}
    aria-valuemax={max}
    aria-valuenow={value}
    aria-valuetext={text}
    bind:clientWidth={width}
    use:vdrag={{
      axis: "x",
      get: () => toT(value),
      set: (t) => onchange(fromT(t)),
      pixels: () => Math.max(1, width - THUMB),
      reset: () => toT(defaultValue ?? value),
      wheelStep: 0.02,
    }}
  >
    <div class="strack"></div>
    <div class="sthumb" style:left="{toT(value) * (width - THUMB)}px"></div>
  </div>
  <span class="stext">{text}</span>
</div>

<style>
  .slider {
    display: flex;
    align-items: center;
    height: 36px;
  }
  .slabel,
  .stext {
    flex: none;
    font: 500 11px var(--mono);
    color: var(--text-2);
  }
  .slabel {
    width: 62px;
  }
  .stext {
    width: 66px;
    color: var(--text-1);
    text-align: right;
  }
  .sbody {
    position: relative;
    flex: 1;
    min-width: 0;
    height: 36px;
    touch-action: pan-y;
  }
  .strack {
    position: absolute;
    top: 15px;
    left: 0;
    right: 0;
    height: 6px;
    background: var(--bg-0);
    border-radius: 3px;
  }
  .sthumb {
    position: absolute;
    top: 4px;
    width: 28px;
    height: 28px;
    border-radius: 50%;
    background: var(--accent);
    border: 4px solid var(--bg-2);
  }
</style>
