<script lang="ts">
  import { reloadPage } from "../lib/phoneIpc";
  import { BUS_IDS, isHardwareBus } from "../lib/types";
  import { mixer } from "../lib/state/mixer.svelte";
  import { ui } from "../lib/state/ui.svelte";
  import ThemeSection from "../components/ThemeSection.svelte";
  import { FROM_HOME_SCREEN, IOS, openUnder } from "./address";
  import RemoveButton from "./RemoveButton.svelte";
  import { DELAYS, LIGHTS, type Look } from "../lib/utils/saver";
  import { saver } from "./saver.svelte";
  import Section from "./Section.svelte";
  import Sheet from "./Sheet.svelte";

  /** A lasting address this phone can use instead of the current one. */
  let { name }: { name: string | null } = $props();

  const MAX_STRIPS = 16; // lm_engine::engine::MAX_STRIPS
  let full = $derived(mixer.strips.length >= MAX_STRIPS);
  const free = (hardware: boolean) =>
    BUS_IDS.some((b) => isHardwareBus(b) === hardware && !mixer.buses.some((x) => x.id === b));
  let sinks = $derived(mixer.devices.filter((d) => d.mediaClass === "Audio/Sink" && !d.nodeName.startsWith("lm.")));

  const TOGGLES = [
    ["notifications", "Desktop notifications"],
    ["micTone", "Microphone warning tone"],
    ["channelSelectors", "Channel selectors"],
    ["sharedAppRules", "Same app routing in all profiles"],
    ["autostart", "Start linuxmeeter at login"],
  ] as const;

  const SAVERS: [Look, string][] = [
    ["standby", "Standby"],
    ["focus", "Focus"],
    ["shade", "Shadow"],
  ];
  const SAVER_HINT: Record<Look, string> = {
    standby: "Black. Only the clock, names, faders, levels and values glow.",
    focus: "Faders and levels stay bright, everything else steps back.",
    shade: "Almost full brightness, with a soft shadow that wanders across in five minutes.",
  };

  const LIGHT_NAMES = ["Dark", "Medium", "Bright"];

  let draft = $state("");
  let taken = $derived(mixer.profiles.includes(draft.trim()));
  function save() {
    if (!draft.trim() || taken) return;
    mixer.saveProfileAs(draft);
    draft = "";
  }
</script>

{#snippet toggle(label: string, on: boolean, flip: () => void)}
  <button class="line" role="switch" aria-checked={on} onclick={flip}>
    <span>{label}</span><span class="state" class:on>{on ? "ON" : "OFF"}</span>
  </button>
{/snippet}

<Sheet title="Settings" close={() => (ui.settingsOpen = false)}>
  <section class="themes-section"><ThemeSection /></section>

  <Section title="This phone">
    {#if FROM_HOME_SCREEN}
      <p>Opened from the home screen.</p>
    {:else if IOS}
      <p>
        <b>No address bar:</b> in Safari, tap Share, then “Add to Home Screen”, and open linuxmeeter from there. It stays
        paired.
      </p>
    {:else}
      <p>
        <b>Keep it at hand:</b> browser menu, then “Add to Home screen”. It stays paired. On its side, the
        button beside the gear hides the address bar.
      </p>
    {/if}
    <p>
      <b>Screen always on:</b>
      {IOS ? "iPhone Settings → Display & Brightness → Auto-Lock → Never." : "set the screen timeout in the phone's display settings."}
    </p>
    <button class="btn" onclick={reloadPage}>Reload this page</button>
    {#if name}
      <button class="btn" onclick={() => openUnder(name!)}>Use the lasting address</button>
      <p>This phone finds the computer by name. Then the page still opens after the router gave the computer another address.</p>
    {/if}
  </Section>

  <Section title="Screen saver (this phone)">
    {@render toggle("Protect the screen from burn-in", saver.settings.on, () => saver.set({ on: !saver.settings.on }))}
    <div class="looks">
      {#each SAVERS as [look, label] (look)}
        <button
          class="big"
          class:active={saver.settings.look === look}
          aria-pressed={saver.settings.look === look}
          onclick={() => saver.set({ look })}><span>{label}</span></button
        >
      {/each}
    </div>
    <p>{SAVER_HINT[saver.settings.look]} The picture also moves by a pixel or two every minute.</p>
    {#if saver.settings.look === "standby"}
      <div class="looks">
        {#each LIGHTS as light, i (light)}
          <button
            class="big"
            class:active={saver.settings.light === light}
            aria-pressed={saver.settings.light === light}
            onclick={() => saver.set({ light })}><span>{LIGHT_NAMES[i]}</span></button
          >
        {/each}
      </div>
    {/if}
    <select
      class="field"
      aria-label="Screen saver starts after"
      value={saver.settings.delay}
      onchange={(e) => saver.set({ delay: Number(e.currentTarget.value) })}
    >
      {#each DELAYS as s (s)}
        <option value={s}>after {s < 60 ? `${s} seconds` : s === 60 ? "1 minute" : `${s / 60} minutes`} without a touch</option>
      {/each}
    </select>
    <p class="after">The first tap only wakes the screen and moves nothing. The moon in the bar switches the saver on and off.</p>
  </Section>

  <Section title="Computer">
    {@render toggle("DEFAULT OUT: all sound through the mixer", mixer.takeDefaultOutput, () => mixer.setDefaultOutput(!mixer.takeDefaultOutput))}
    {#each TOGGLES as [key, label]}
      {@render toggle(label, ui.settings[key], () => ui.set({ [key]: !ui.settings[key] }))}
    {/each}
  </Section>

  <Section title="Volume keys control ({mixer.profileName})">
    <select class="field" aria-label="Volume keys" value={mixer.volumeDevice ?? ""} onchange={(e) => mixer.setVolumeDevice(e.currentTarget.value || null)}>
      <option value="">Desktop default</option>
      {#each sinks as d (d.nodeName)}<option value={d.nodeName}>{d.description}</option>{/each}
      {#if mixer.volumeDevice && !sinks.some((d) => d.nodeName === mixer.volumeDevice)}
        <option value={mixer.volumeDevice}>{mixer.volumeDevice} (not connected)</option>
      {/if}
    </select>
  </Section>

  <Section title="Profiles">
    {#each mixer.profiles as p (p)}
      <div class="line">
        <span>{p}</span>
        {#if p === mixer.profileName}<span class="state on">ACTIVE</span>{:else}
          <div class="del"><RemoveButton label="Delete" onremove={() => mixer.deleteProfile(p)} /></div>
        {/if}
      </div>
    {/each}
    <form class="save" onsubmit={(e) => (e.preventDefault(), save())}>
      <input class="field" placeholder="Save as new profile" maxlength="48" autocomplete="off" bind:value={draft} />
      <button class="btn" disabled={!draft.trim() || taken}>{taken ? "Exists" : "Save"}</button>
    </form>
  </Section>

  <Section title="Add a channel">
    <div class="grid">
      <button class="big" disabled={full} onclick={() => mixer.addStrip("hardware")}><span>+ Microphone / line in</span></button>
      <button class="big" disabled={full} onclick={() => mixer.addStrip("virtual")}><span>+ Virtual input</span></button>
      <button class="big" disabled={!free(true)} onclick={() => mixer.addBus(true)}><span>+ Hardware output</span></button>
      <button class="big" disabled={!free(false)} onclick={() => mixer.addBus(false)}><span>+ Virtual microphone</span></button>
    </div>
  </Section>

  <Section
    title="linuxmeeter {ui.settings.version}"
    hint="Updates, backups, global shortcuts, the clock helper and the pairing code are in the settings on the computer."
  />
</Sheet>

<style>
  p {
    margin-bottom: 8px;
    font-size: 13px;
    line-height: 1.45;
    color: var(--text-2);
  }
  p b {
    color: var(--text-1);
  }
  .btn + .btn {
    margin-top: 8px;
  }
  .btn + p {
    margin-top: 6px;
    font-size: 12px;
  }
  .looks {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    grid-gap: 8px;
    margin: 10px 0 8px;
  }
  .looks .big {
    justify-content: center;
    padding: 0 4px;
  }
  .after {
    margin-top: 8px;
  }
  .line {
    width: 100%;
    min-height: 44px;
    display: flex;
    align-items: center;
    font-size: 14px;
    text-align: left;
    border-bottom: 1px solid var(--border-0);
  }
  .line > span:first-child {
    flex: 1;
    min-width: 0;
    padding-right: 10px;
  }
  .state {
    flex: none;
    min-width: 52px;
    padding: 6px;
    font: 600 11px var(--mono);
    text-align: center;
    color: var(--text-2);
    background: var(--bg-3);
    border: 1px solid var(--border-0);
    border-radius: 4px;
  }
  .state.on {
    color: var(--accent);
    background: var(--accent-glow);
    border-color: var(--accent);
  }
  .del {
    flex: none;
    width: 150px;
  }
  .save {
    display: flex;
    margin-top: 8px;
  }
  .save .btn {
    flex: none;
    width: 80px;
    margin-left: 8px;
  }
</style>
