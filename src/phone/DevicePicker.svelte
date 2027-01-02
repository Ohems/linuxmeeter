<script lang="ts">
  /** The hardware behind a strip or an A bus, and which two of its channels. */
  import type { ChannelPair, DeviceInfo } from "../lib/types";
  import { ui } from "../lib/state/ui.svelte";
  interface Props {
    devices: DeviceInfo[];
    value: string | null;
    /** Last-known friendly name, shown instead of the raw node name while
     * the device is unplugged. */
    missingLabel?: string | null;
    /** Engine-computed presence of the bound node; false marks the entry
     * as not connected. The entry is listed whenever the value is not among
     * the published devices, so a present but unlisted node still shows. */
    present?: boolean;
    channels: ChannelPair;
    onchange: (node: string, channels: ChannelPair) => void;
  }
  let { devices, value, missingLabel = null, present = true, channels, onchange }: Props = $props();
  let count = $derived(devices.find((d) => d.nodeName === value)?.channels ?? 0);

  function pick(side: 0 | 1, text: string) {
    const v = text === "" ? null : Number(text);
    const pair: [number | null, number | null] = [channels?.[0] ?? null, channels?.[1] ?? null];
    pair[side] = v;
    onchange(value!, pair[0] === null && pair[1] === null ? null : pair);
  }
</script>

<select class="field" aria-label="Device" value={value ?? ""} onchange={(e) => onchange(e.currentTarget.value, null)}>
  {#each devices as d (d.nodeName)}<option value={d.nodeName}>{d.description}</option>{/each}
  {#if value && !devices.some((d) => d.nodeName === value)}
    <option value={value}>{missingLabel ?? value}{present ? "" : " (not connected)"}</option>
  {/if}
</select>
{#if ui.settings.channelSelectors && count > 2 && value}
  <div class="pair">
    {#each [["Left", 0], ["Right", 1]] as const as [label, side]}
      <label>
        {label}
        <select class="field" value={String(channels?.[side] ?? "")} onchange={(e) => pick(side, e.currentTarget.value)}>
          <option value="">{channels ? "none" : `${side + 1} (default)`}</option>
          {#each { length: count } as _, i}<option value={String(i)}>channel {i + 1}</option>{/each}
        </select>
      </label>
    {/each}
  </div>
{/if}

<style>
  .pair {
    display: grid;
    grid-template-columns: 1fr 1fr;
    grid-gap: 8px;
    margin-top: 8px;
  }
  label {
    font-size: 12px;
    color: var(--text-2);
  }
</style>
