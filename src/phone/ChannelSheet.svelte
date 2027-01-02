<script lang="ts">
  /** Everything about one strip or bus. */
  import { isHardwareBus, type BusState, type StripState } from "../lib/types";
  import type { Target } from "../lib/ipc";
  import { mixer } from "../lib/state/mixer.svelte";
  import { ui } from "../lib/state/ui.svelte";
  import { dynActive, limiterReduction } from "../lib/utils/dynamics";
  import ColorPad from "../components/ColorPad.svelte";
  import GrMeter from "../components/GrMeter.svelte";
  import Slider from "../components/Slider.svelte";
  import DevicePicker from "./DevicePicker.svelte";
  import RemoveButton from "./RemoveButton.svelte";
  import Section from "./Section.svelte";
  import Sheet from "./Sheet.svelte";

  interface Props {
    strip?: StripState;
    bus?: BusState;
    close: () => void;
  }
  let { strip, bus, close }: Props = $props();

  let channel = $derived((strip ?? bus)!);
  let target = $derived<Target>(strip ? { strip: strip.id } : { bus: bus!.id });
  let sources = $derived(mixer.devices.filter((d) => d.mediaClass === "Audio/Source"));
  let sinks = $derived(mixer.devices.filter((d) => d.mediaClass === "Audio/Sink"));

  function remove() {
    close();
    if (strip) mixer.removeStrip(strip.id);
    else if (bus) mixer.removeBus(bus.id);
  }
</script>

<Sheet title={bus ? `${bus.id} ${bus.label}` : channel.label} {close}>
  {#if strip}
    <Section title="Send to">
      <div class="grid">
        {#each mixer.buses as b (b.id)}
          <button
            class="big"
            class:active={strip.routes[b.id]}
            aria-pressed={!!strip.routes[b.id]}
            onclick={() => mixer.setRoute(strip!.id, b.id, !strip!.routes[b.id])}
          >
            <b>{b.id}</b><span>{b.label}</span>
          </button>
        {/each}
      </div>
    </Section>

    <Section title="Sound">
      <div class="grid">
        <button class="big" class:active={strip.eq.enabled} onclick={() => (ui.eqStrip = strip!.id)}>
          <b>EQ</b><span>{strip.eq.enabled ? "on" : "off"}</span>
        </button>
        <button class="big" class:active={dynActive(strip)} onclick={() => (ui.dynStrip = strip!.id)}>
          <b>DYN</b><span>{[strip.denoise && "noise", strip.gate.enabled && "gate", strip.comp.enabled && "comp"].filter(Boolean).join(" ") || "off"}</span>
        </button>
      </div>
      <div class="colorpad"><ColorPad {strip} /></div>
    </Section>

    {#if strip.kind === "hardware"}
      <Section title="Input device">
        <DevicePicker
          devices={sources}
          value={strip.hwKey}
          missingLabel={strip.hwLabel}
          present={strip.hwPresent}
          channels={strip.channels ?? null}
          onchange={(node, ch) => mixer.setStripDevice(strip!.id, node, ch)}
        />
      </Section>
    {/if}
  {:else if bus}
    <Section title="Plays" hint="The inputs you hear on this bus.">
      <div class="grid">
        {#each mixer.strips as s (s.id)}
          <button
            class="big"
            class:active={s.routes[bus.id]}
            aria-pressed={!!s.routes[bus.id]}
            onclick={() => mixer.setRoute(s.id, bus!.id, !s.routes[bus!.id])}
          >
            <span>{s.label}</span>
          </button>
        {/each}
      </div>
    </Section>

    <Section title="Sound">
      <div class="grid">
        {#if isHardwareBus(bus.id)}
          <button class="big" class:active={bus.eq.enabled} onclick={() => (ui.eqBus = bus!.id)}>
            <b>EQ</b><span>{bus.eq.enabled ? "on" : "off"}</span>
          </button>
        {/if}
        <button
          class="big"
          class:active={bus.limiter.enabled}
          aria-pressed={bus.limiter.enabled}
          onclick={() => mixer.setLimiterParams(bus!.id, { ...bus!.limiter, enabled: !bus!.limiter.enabled })}
        >
          <b>LIMITER</b><span>{bus.limiter.enabled ? "on" : "off"}</span>
        </button>
      </div>
      <Slider
        label="LIMIT"
        min={-12}
        max={0}
        value={bus.limiter.thresholdDb}
        text={`${bus.limiter.thresholdDb.toFixed(1)} dB`}
        onchange={(v) => mixer.setLimiterParams(bus!.id, { ...bus!.limiter, thresholdDb: Math.round(v * 10) / 10 })}
      />
      <GrMeter
        key={`bp:${bus.id}`}
        width={260}
        deps={[bus.gainDb, bus.limiter.thresholdDb, bus.limiter.enabled, bus.mute]}
        reduction={(pre) => (bus!.mute ? 0 : limiterReduction(pre, bus!.gainDb, bus!.limiter.thresholdDb, bus!.limiter.enabled))}
      />
    </Section>

    {#if isHardwareBus(bus.id)}
      <Section title="Output device">
        <DevicePicker
          devices={sinks}
          value={bus.targetHwKey}
          missingLabel={bus.targetLabel}
          present={bus.targetPresent}
          channels={bus.channels ?? null}
          onchange={(node, ch) => mixer.setBusTarget(bus!.id, node, ch)}
        />
      </Section>
    {/if}
  {/if}

  <Section title="Name" hint="Other programs see the device under this name.">
    <input
      class="field"
      maxlength="32"
      autocomplete="off"
      value={channel.label}
      onchange={(e) => mixer.rename(target, e.currentTarget.value)}
    />
    <div class="remove"><RemoveButton label={strip ? "Remove this input" : "Remove this bus"} onremove={remove} /></div>
  </Section>
</Sheet>

<style>
  .colorpad {
    margin-top: 10px;
  }
  .remove {
    margin-top: 12px;
  }
</style>
