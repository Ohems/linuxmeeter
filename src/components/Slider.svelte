<script lang="ts">
  /** A labelled slider for fingers (phone page). */
  interface Props {
    label: string;
    min: number;
    max: number;
    value: number;
    text: string;
    /** Even travel per octave / ratio (min must be > 0). */
    log?: boolean;
    onchange: (v: number) => void;
  }
  let { label, min, max, value, text, log = false, onchange }: Props = $props();
  const STEPS = 500;
  let pos = $derived(Math.round(STEPS * (log ? Math.log(value / min) / Math.log(max / min) : (value - min) / (max - min))));
  const at = (p: number) => (log ? min * Math.pow(max / min, p / STEPS) : min + ((max - min) * p) / STEPS);
</script>

<label class="slider">
  <span class="slabel">{label}</span>
  <input type="range" min="0" max={STEPS} value={pos} oninput={(e) => onchange(at(Number(e.currentTarget.value)))} />
  <span class="stext">{text}</span>
</label>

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
  input {
    flex: 1;
    min-width: 0;
    height: 36px;
    margin: 0;
    background: transparent;
    -webkit-appearance: none;
    appearance: none;
  }
  input::-webkit-slider-runnable-track {
    height: 6px;
    background: var(--bg-0);
    border-radius: 3px;
  }
  input::-moz-range-track {
    height: 6px;
    background: var(--bg-0);
    border-radius: 3px;
  }
  input::-webkit-slider-thumb {
    -webkit-appearance: none;
    width: 28px;
    height: 28px;
    margin-top: -11px;
    border-radius: 50%;
    background: var(--accent);
    border: 4px solid var(--bg-2);
  }
  input::-moz-range-thumb {
    width: 20px;
    height: 20px;
    border-radius: 50%;
    background: var(--accent);
    border: 4px solid var(--bg-2);
  }
</style>
