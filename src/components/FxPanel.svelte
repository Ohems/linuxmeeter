<script lang="ts">
  import { onMount, untrack } from "svelte";
  import type { StripState } from "../lib/types";
  import { mixer } from "../lib/state/mixer.svelte";
  import { ui } from "../lib/state/ui.svelte";
  import ToolDialog from "./ToolDialog.svelte";
  import Knob from "./Knob.svelte";

  /** Pure UI mock: every control here only moves local state, nothing talks to
   *  the engine. The processor order mirrors filterchain.rs — gate → comp → EQ,
   *  with the voice color being extra bands of the same EQ plugin — and the
   *  inserts are placed where a real implementation would patch them in. */

  interface InsertState {
    /** IN applies the insert, OUT bypasses it. */
    applied: boolean;
    slotText: string;
    slot: number | null;
  }
  interface StripFx {
    a: InsertState;
    b: InsertState;
  }
  interface FxSend {
    open: boolean;
    levelDb: number;
    pre: boolean;
  }
  interface FxBus {
    id: string;
    label: string;
    applied: boolean;
    slotText: string;
    slot: number | null;
    mute: boolean;
    outputs: Record<string, boolean>;
  }
  interface RackSlot {
    index: number;
    name: string | null;
    inLevel: number;
    outLevel: number;
  }

  const newInsert = (): InsertState => ({ applied: false, slotText: "", slot: null });
  /** Display-only fallbacks for strips the seeding effect has not reached yet;
   *  every mutation goes through the ensure* helpers below. */
  const BLANK_INS = newInsert();
  const BLANK_FX: StripFx = { a: BLANK_INS, b: BLANK_INS };
  const BLANK_SEND: FxSend = { open: false, levelDb: -12, pre: false };

  const insertState = $state<Record<number, StripFx>>({});
  const sendState = $state<Record<number, Record<string, FxSend>>>({});

  function ensureStrip(id: number): StripFx {
    if (!insertState[id]) insertState[id] = { a: newInsert(), b: newInsert() };
    return insertState[id];
  }
  function ensureSend(stripId: number, busId: string): FxSend {
    const perStrip = (sendState[stripId] ??= {});
    if (!perStrip[busId]) perStrip[busId] = { ...BLANK_SEND };
    return perStrip[busId];
  }

  const DEMO_RACK: Record<number, string> = {
    1: "LSP Reverb (hall)",
    3: "Calf Compressor",
    4: "ZamAudio Delay",
    6: "Dragonfly Room",
    8: "LSP Spectrum x12",
    11: "Invada EQ",
  };
  const rack = $state<RackSlot[]>(
    Array.from({ length: 99 }, (_, i) => {
      const name = DEMO_RACK[i + 1] ?? null;
      return {
        index: i + 1,
        name,
        // Set slots start mid-scale so the bars look alive immediately.
        inLevel: name ? -30 - (i % 5) * 4 : -90,
        outLevel: name ? -34 - (i % 5) * 4 : -90,
      };
    }),
  );

  const fxBuses = $state<FxBus[]>([
    { id: "FX 1", label: "Reverb", applied: true, slotText: "1", slot: 1, mute: false, outputs: { A1: true, A2: true } },
    { id: "FX 2", label: "Delay", applied: false, slotText: "4", slot: 4, mute: false, outputs: { A1: true } },
  ]);

  const PLUGIN_CHOICES = [
    "LSP Reverb (hall)",
    "LSP Reverb (room)",
    "Calf Compressor",
    "Calf Reverb",
    "ZamAudio Delay",
    "Dragonfly Room",
    "Dragonfly Hall",
    "LSP Spectrum x12",
    "LSP Limiter",
    "Invada EQ",
  ] as const;
  let replaceWith = $state<string>(PLUGIN_CHOICES[0]);
  let activeSlot = $state<number | null>(null);
  let status = $state("UI mock — no audio processing behind these controls yet.");

  let active = $derived(activeSlot === null ? null : rack[activeSlot - 1]);

  /** Which insert or FX bus each rack slot feeds, shown under the plugin name. */
  let connections = $derived.by(() => {
    const map = new Map<number, string[]>();
    const add = (slot: number | null, label: string) => {
      if (slot === null) return;
      const list = map.get(slot) ?? [];
      list.push(label);
      map.set(slot, list);
    };
    for (const s of mixer.strips) {
      const fx = insertState[s.id];
      if (!fx) continue;
      add(fx.a.slot, `${s.label} INS A${fx.a.applied ? "" : " (out)"}`);
      add(fx.b.slot, `${s.label} INS B${fx.b.applied ? "" : " (out)"}`);
    }
    for (const b of fxBuses) add(b.slot, `${b.id}${b.applied ? "" : " (out)"}`);
    return map;
  });

  // Give every strip its mock state, and seed a few demo connections so the
  // rack shows what linked rows look like. Runs again when strips appear late.
  let seeded = false;
  $effect(() => {
    const strips = mixer.strips;
    if (strips.length === 0) return;
    untrack(() => {
      for (const s of strips) {
        ensureStrip(s.id);
        for (const b of fxBuses) ensureSend(s.id, b.id);
      }
      if (seeded) return;
      seeded = true;
      const [first, second, third, fourth] = strips;
      if (first) {
        Object.assign(ensureStrip(first.id).a, { applied: true, slotText: "3", slot: 3 });
        Object.assign(ensureSend(first.id, "FX 1"), { open: true, levelDb: -12, pre: true });
      }
      if (second) Object.assign(ensureStrip(second.id).b, { applied: true, slotText: "6", slot: 6 });
      if (third) Object.assign(ensureSend(third.id, "FX 1"), { open: true, levelDb: -18, pre: false });
      if (fourth) Object.assign(ensureSend(fourth.id, "FX 2"), { open: true, levelDb: -9, pre: true });
    });
  });

  // Fake live input/output levels for the rack rows.
  onMount(() => {
    const walk = (level: number, center: number): number =>
      Math.max(-66, Math.min(-4, level + (Math.random() - 0.5) * 14 + (center - level) * 0.08));
    const timer = setInterval(() => {
      for (const slot of rack) {
        if (!slot.name) continue;
        slot.inLevel = walk(slot.inLevel, -30);
        slot.outLevel = walk(slot.outLevel, -34);
      }
    }, 160);
    return () => clearInterval(timer);
  });

  function onSlotInput(e: Event, ins: { slotText: string }): void {
    const el = e.currentTarget as HTMLInputElement;
    const v = el.value.replace(/\D/g, "").slice(0, 2);
    ins.slotText = v;
    el.value = v;
  }

  function parseSlot(text: string): number | null {
    if (!text) return null;
    const n = Number(text);
    return Number.isInteger(n) && n >= 1 && n <= 99 ? n : null;
  }

  function pluginName(slot: number | null): string {
    if (slot === null) return "—";
    return rack[slot - 1]?.name ?? "(empty slot)";
  }

  function selectInsert(stripId: number, which: "a" | "b", what: string): void {
    const ins = ensureStrip(stripId)[which];
    ins.slot = parseSlot(ins.slotText);
    status =
      ins.slot === null
        ? `Mock: ${what} has no FX slot selected.`
        : `Mock: ${what} points at slot ${ins.slot} — ${pluginName(ins.slot)}.`;
  }

  function selectBusSlot(bus: FxBus): void {
    bus.slot = parseSlot(bus.slotText);
    status =
      bus.slot === null
        ? `Mock: ${bus.id} has no FX slot selected.`
        : `Mock: ${bus.id} points at slot ${bus.slot} — ${pluginName(bus.slot)}.`;
  }

  function openSends(busId: string): { label: string; send: FxSend }[] {
    const out: { label: string; send: FxSend }[] = [];
    for (const s of mixer.strips) {
      const send = sendState[s.id]?.[busId];
      if (send?.open) out.push({ label: s.label, send });
    }
    return out;
  }

  function setReplace(): void {
    if (!active) return;
    active.name = replaceWith;
    status = `Mock: slot ${active.index} now runs ${replaceWith}.`;
  }

  function openPlugin(): void {
    if (!active?.name) return;
    status = `Mock: would open the plugin UI of ${active.name} (slot ${active.index}).`;
  }

  const SEGMENTS = [0, 1, 2, 3, 4, 5, 6, 7];
  function litCount(level: number): number {
    return Math.max(0, Math.min(SEGMENTS.length, Math.round(((level + 60) / 60) * SEGMENTS.length)));
  }
</script>

{#snippet insertBlock(strip: StripState, ins: InsertState, which: "a" | "b", label: string)}
  <div class="block insert" class:applied={ins.applied}>
    <span class="blabel">{label}</span>
    <button
      class="inout"
      class:on={ins.applied}
      aria-pressed={ins.applied}
      title="IN applies the insert, OUT bypasses it"
      onclick={() => {
        const real = ensureStrip(strip.id)[which];
        real.applied = !real.applied;
      }}
    >
      {ins.applied ? "IN" : "OUT"}
    </button>
    <div class="selrow">
      <input
        class="slotinput"
        value={ins.slotText}
        inputmode="numeric"
        aria-label="FX slot for {label} on {strip.label}"
        oninput={(e) => onSlotInput(e, ensureStrip(strip.id)[which])}
      />
      <button class="selbtn" onclick={() => selectInsert(strip.id, which, `${strip.label} ${label}`)}>SELECT</button>
    </div>
    <span class="pname" title={pluginName(ins.slot)}>{pluginName(ins.slot)}</span>
  </div>
{/snippet}

{#snippet vu(level: number, kind: "in" | "out")}
  <span class="vu {kind}" aria-hidden="true">
    {#each SEGMENTS as seg (seg)}<i class:lit={litCount(level) > seg}></i>{/each}
  </span>
{/snippet}

<ToolDialog
  title="FX routing"
  context={mixer.profileName}
  icon="fx"
  width="min(1240px, 100vw - 24px)"
  close={() => (ui.fxOpen = false)}
>
  <div class="fxbody">
    <section class="col channels">
      <h3>Input channels</h3>
      <div class="colscroll">
        {#each mixer.strips as strip (strip.id)}
          {@const fx = insertState[strip.id] ?? BLANK_FX}
          <div class="chstrip">
            <div class="chhead">
              <strong>{strip.label}</strong>
              <span>{strip.kind === "hardware" ? "Hardware" : "Virtual"}</span>
            </div>
            <div class="chain">
              <div class="block" class:off={!strip.gate.enabled} title="Gate — first in the engine's chain">
                <span class="blabel">GATE</span>
                <span class="bstate">{strip.gate.enabled ? "ON" : "OFF"}</span>
              </div>
              {@render insertBlock(strip, fx.a, "a", "INS A")}
              <div class="block" class:off={!strip.comp.enabled} title="Compressor">
                <span class="blabel">COMP</span>
                <span class="bstate">{strip.comp.enabled ? "ON" : "OFF"}</span>
              </div>
              <div
                class="block"
                class:off={!strip.eq.enabled}
                title="EQ + voice color — the color pad is extra bands of the same EQ plugin"
              >
                <span class="blabel">EQ·COLOR</span>
                <span class="bstate">{strip.eq.enabled ? "ON" : "OFF"}</span>
              </div>
              {@render insertBlock(strip, fx.b, "b", "INS B")}
              <div class="block" title="Strip volume (fader)">
                <span class="blabel">VOL</span>
                <span class="bstate">{strip.gainDb.toFixed(1)} dB</span>
              </div>
            </div>
            <div class="sends">
              <span class="grouplabel">FX bus sends</span>
              {#each fxBuses as bus (bus.id)}
                {@const snd = sendState[strip.id]?.[bus.id] ?? BLANK_SEND}
                <div class="sendrow" class:open={snd.open}>
                  <button
                    class="sendname"
                    class:active={snd.open}
                    aria-pressed={snd.open}
                    title="Open or close the send from {strip.label} to {bus.id}"
                    onclick={() => {
                      const s = ensureSend(strip.id, bus.id);
                      s.open = !s.open;
                    }}
                  >
                    {bus.id}
                  </button>
                  <Knob
                    label="SEND"
                    min={-40}
                    max={0}
                    value={snd.levelDb}
                    defaultValue={-12}
                    onchange={(v) => {
                      ensureSend(strip.id, bus.id).levelDb = v;
                    }}
                  />
                  <button
                    class="ppbtn"
                    class:pre={snd.pre}
                    title="PRE takes the send before the fader, POST after it"
                    onclick={() => {
                      const s = ensureSend(strip.id, bus.id);
                      s.pre = !s.pre;
                    }}
                  >
                    {snd.pre ? "PRE" : "POST"}
                  </button>
                </div>
              {/each}
            </div>
          </div>
        {:else}
          <p class="none">No input strips.</p>
        {/each}
      </div>
    </section>

    <section class="col rackcol">
      <h3>FX rack</h3>
      <div class="colscroll racklist">
        {#each rack as slot (slot.index)}
          {@const conns = connections.get(slot.index) ?? []}
          {@const rowLabel = `FX slot ${slot.index}${slot.name ? `: ${slot.name}` : " (empty)"}`}
          <div
            class="rackrow"
            role="button"
            tabindex="0"
            class:active={activeSlot === slot.index}
            class:empty={!slot.name}
            aria-pressed={activeSlot === slot.index}
            aria-label={rowLabel}
            onclick={() => (activeSlot = slot.index)}
            onkeydown={(e) => {
              if (e.key === "Enter" || e.key === " ") {
                e.preventDefault();
                activeSlot = slot.index;
              }
            }}
          >
            <span class="idx">{slot.index}</span>
            <span class="rname">
              <span class="nm">{slot.name ?? "—"}</span>
              {#if conns.length}<small>{conns.join(" · ")}</small>{/if}
            </span>
            <span class="vus">
              {@render vu(slot.inLevel, "in")}
              {@render vu(slot.outLevel, "out")}
            </span>
          </div>
        {/each}
      </div>
      <div class="racktools">
        <select class="tool-input" bind:value={replaceWith} aria-label="Plugin to load into the active slot">
          {#each PLUGIN_CHOICES as p (p)}<option value={p}>{p}</option>{/each}
        </select>
        <button class="tool-btn" disabled={activeSlot === null || !active?.name} onclick={openPlugin}>OPEN</button>
        <button class="tool-btn" disabled={activeSlot === null} onclick={setReplace}>
          {active?.name ? "REPLACE" : "SET"}
        </button>
      </div>
      <p class="status">{status}</p>
    </section>

    <section class="col busescol">
      <h3>FX buses</h3>
      <div class="colscroll">
        {#each fxBuses as bus (bus.id)}
          <div class="fxbus">
            <div class="chhead">
              <strong>{bus.id}</strong>
              <span>{bus.label}</span>
            </div>
            <div class="busassign">
              <button
                class="inout"
                class:on={bus.applied}
                aria-pressed={bus.applied}
                title="IN applies the bus FX, OUT bypasses it"
                onclick={() => (bus.applied = !bus.applied)}
              >
                {bus.applied ? "IN" : "OUT"}
              </button>
              <input
                class="slotinput"
                value={bus.slotText}
                inputmode="numeric"
                aria-label="FX slot for {bus.id}"
                oninput={(e) => onSlotInput(e, bus)}
              />
              <button class="selbtn" onclick={() => selectBusSlot(bus)}>SELECT</button>
            </div>
            <div class="pname" title={pluginName(bus.slot)}>{pluginName(bus.slot)}</div>
            <div class="senders">
              <span class="grouplabel">Open sends</span>
              {#each openSends(bus.id) as { label, send } (label)}
                <div class="senderow">
                  <span class="sname">{label}</span>
                  <span>{send.levelDb.toFixed(1)} dB</span>
                  <span class="pp">{send.pre ? "PRE" : "POST"}</span>
                </div>
              {:else}
                <p class="none">No open sends.</p>
              {/each}
            </div>
            <div class="outputs">
              <span class="grouplabel">Outputs</span>
              <div class="outrow">
                {#each mixer.buses as out (out.id)}
                  <button
                    class="rbtn"
                    class:active={!!bus.outputs[out.id]}
                    aria-pressed={!!bus.outputs[out.id]}
                    title="Assign {bus.id} to {out.id} {out.label}"
                    onclick={() => (bus.outputs[out.id] = !bus.outputs[out.id])}
                  >
                    {out.id}
                  </button>
                {/each}
              </div>
            </div>
            <button
              class="mutebtn"
              class:active={bus.mute}
              aria-pressed={bus.mute}
              onclick={() => (bus.mute = !bus.mute)}
            >
              MUTE
            </button>
          </div>
        {/each}
      </div>
    </section>
  </div>
</ToolDialog>

<style>
  .fxbody {
    display: flex;
    gap: 10px;
    padding: 12px;
    height: min(640px, calc(100vh - 140px));
    min-height: 0;
  }
  .col {
    display: flex;
    flex-direction: column;
    min-height: 0;
    background: var(--bg-1);
    border: 1px solid var(--border-0);
    border-radius: 4px;
  }
  .col h3 {
    margin: 0;
    padding: 8px 10px;
    font-size: 10px;
    text-transform: uppercase;
    letter-spacing: 0.08em;
    color: var(--text-2);
    border-bottom: 1px solid var(--border-0);
  }
  .channels {
    flex: 1 1 0;
    min-width: 0;
  }
  .rackcol {
    flex: 0 0 300px;
  }
  .busescol {
    flex: 0 0 250px;
  }
  .colscroll {
    overflow-y: auto;
    min-height: 0;
    flex: 1;
    padding: 8px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    scrollbar-gutter: stable;
  }
  .chstrip, .fxbus {
    background: var(--bg-2);
    border: 1px solid var(--border-0);
    border-radius: 4px;
    box-shadow: inset 0 1px 0 var(--hl-top);
    padding: 8px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .chhead {
    display: flex;
    align-items: baseline;
    gap: 8px;
    font-size: 12px;
  }
  .chhead span {
    font-size: 10px;
    color: var(--text-3);
    text-transform: uppercase;
    letter-spacing: 0.06em;
  }
  .chain {
    display: flex;
    align-items: center;
    gap: 9px;
    flex-wrap: wrap;
  }
  .block {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 3px;
    padding: 5px 6px;
    min-width: 52px;
    background: var(--bg-3);
    border: 1px solid var(--border-0);
    border-radius: 3px;
    box-shadow: inset 0 1px 0 var(--hl-top);
  }
  .block:not(:first-child)::before {
    content: "";
    position: absolute;
    left: -6px;
    top: 50%;
    width: 4px;
    height: 4px;
    border-top: 1px solid var(--border-1);
    border-right: 1px solid var(--border-1);
    transform: translateY(-50%) rotate(45deg);
  }
  .block.off {
    opacity: 0.45;
  }
  .block.insert {
    min-width: 104px;
  }
  .block.insert.applied {
    border-color: var(--accent);
  }
  .blabel {
    font: 500 9px var(--mono);
    letter-spacing: 0.06em;
    color: var(--text-2);
  }
  .bstate {
    font: 500 9px var(--mono);
    color: var(--text-3);
  }
  .inout {
    height: 18px;
    min-width: 36px;
    font: 500 9px var(--mono);
    letter-spacing: 0.06em;
    background: var(--bg-4);
    color: var(--text-2);
    border: 1px solid var(--border-0);
    border-radius: 2px;
  }
  .inout:hover {
    color: var(--text-1);
  }
  .inout.on {
    background: var(--accent-glow);
    color: var(--accent);
    border-color: var(--accent);
  }
  .selrow, .busassign {
    display: flex;
    align-items: center;
    gap: 3px;
  }
  .slotinput {
    width: 34px;
    height: 18px;
    padding: 0 2px;
    font: 500 10px var(--mono);
    text-align: center;
    background: var(--bg-1);
    color: var(--text-1);
    border: 1px solid var(--border-1);
    border-radius: 2px;
  }
  .slotinput:focus-visible {
    border-color: var(--accent);
    outline: none;
  }
  .selbtn {
    height: 18px;
    padding: 0 5px;
    font: 500 8px var(--mono);
    letter-spacing: 0.05em;
    background: var(--bg-3);
    color: var(--text-2);
    border: 1px solid var(--border-0);
    border-radius: 2px;
  }
  .selbtn:hover {
    background: var(--bg-4);
    color: var(--text-1);
  }
  .pname {
    max-width: 120px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 10px;
    color: var(--text-2);
  }
  .sends, .senders, .outputs {
    display: flex;
    flex-direction: column;
    gap: 5px;
    border-top: 1px solid var(--border-0);
    padding-top: 6px;
  }
  .grouplabel {
    font-size: 9px;
    text-transform: uppercase;
    letter-spacing: 0.08em;
    color: var(--text-3);
  }
  .sendrow {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .sendrow:not(.open) {
    opacity: 0.55;
  }
  .sendname {
    width: 42px;
    height: 20px;
    font: 500 9px var(--mono);
    letter-spacing: 0.06em;
    background: var(--bg-3);
    color: var(--text-3);
    border: 1px solid var(--border-0);
    border-radius: 2px;
    box-shadow: inset 0 1px 0 var(--hl-top);
  }
  .sendname:hover {
    background: var(--bg-4);
    color: var(--text-2);
  }
  .sendname.active {
    background: var(--accent-glow);
    color: var(--accent);
    border-color: var(--accent);
  }
  .ppbtn {
    width: 40px;
    height: 18px;
    font: 500 9px var(--mono);
    letter-spacing: 0.05em;
    background: var(--bg-3);
    color: var(--text-3);
    border: 1px solid var(--border-0);
    border-radius: 2px;
  }
  .ppbtn:hover {
    background: var(--bg-4);
    color: var(--text-2);
  }
  .ppbtn.pre {
    background: var(--accent-glow);
    color: var(--accent);
    border-color: var(--accent);
  }
  .racklist {
    gap: 3px;
    padding: 6px;
  }
  .rackrow {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 5px 8px;
    background: var(--bg-2);
    border: 1px solid var(--border-0);
    border-radius: 3px;
    cursor: pointer;
    text-align: left;
    color: var(--text-1);
    font-size: 11px;
  }
  .rackrow:hover {
    background: var(--bg-3);
  }
  .rackrow:focus-visible {
    outline: 1px solid var(--focus-ring);
    outline-offset: -1px;
  }
  .rackrow.active {
    border-color: var(--accent);
    background: var(--accent-glow);
  }
  .rackrow.empty {
    color: var(--text-3);
  }
  .idx {
    width: 22px;
    text-align: right;
    font: 500 10px var(--mono);
    color: var(--text-2);
  }
  .rname {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .nm {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .rname small {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 9px;
    color: var(--accent);
  }
  .vus {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .vu {
    display: flex;
    gap: 2px;
  }
  .vu i {
    width: 4px;
    height: 6px;
    background: var(--bg-4);
    border-radius: 1px;
  }
  .vu.in i.lit {
    background: var(--accent);
  }
  .vu.out i.lit {
    background: var(--meter-green);
  }
  .racktools {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 8px;
    border-top: 1px solid var(--border-0);
  }
  .racktools select {
    flex: 1;
    height: 26px;
    min-height: 26px;
    font-size: 11px;
  }
  .status {
    margin: 0;
    padding: 6px 10px;
    min-height: 26px;
    font-size: 10px;
    color: var(--text-3);
    border-top: 1px solid var(--border-0);
  }
  .senderow {
    display: flex;
    justify-content: space-between;
    gap: 6px;
    padding: 3px 6px;
    font-size: 10px;
    color: var(--text-2);
    background: var(--bg-3);
    border-radius: 2px;
  }
  .sname {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pp {
    font: 500 9px var(--mono);
    color: var(--accent);
  }
  .outrow {
    display: flex;
    gap: 4px;
    flex-wrap: wrap;
  }
  .rbtn {
    flex: 1;
    min-width: 28px;
    height: 20px;
    font: 500 9px var(--mono);
    letter-spacing: 0.06em;
    background: var(--bg-3);
    color: var(--text-3);
    border: 1px solid var(--border-0);
    border-radius: 2px;
    box-shadow: inset 0 1px 0 var(--hl-top);
  }
  .rbtn:hover {
    background: var(--bg-4);
    color: var(--text-2);
  }
  .rbtn.active {
    background: var(--accent-glow);
    color: var(--accent);
    border-color: var(--accent);
  }
  .mutebtn {
    height: 22px;
    font: 500 10px var(--mono);
    letter-spacing: 0.08em;
    background: var(--bg-3);
    color: var(--text-3);
    border: 1px solid var(--border-0);
    border-radius: 2px;
    box-shadow: inset 0 1px 0 var(--hl-top);
  }
  .mutebtn:hover {
    background: var(--bg-4);
    color: var(--text-2);
  }
  .mutebtn.active {
    background: var(--mute);
    color: #1a0506;
    border-color: var(--mute);
  }
  .none {
    margin: 0;
    font-size: 10px;
    color: var(--text-3);
  }
</style>
