/** Reactive control state + optimistic mutations.
 *
 * User interaction writes local state immediately, then forwards to the
 * backend. Continuous controls (fader drags) throttle IPC to one call per
 * animation frame, with a guaranteed final send.
 */
import { CH_NULL, type AppRoute, type AppState, type BusId, type BusState, type ChannelPair, type StripKind, type CompParams, type DeviceInfo, type EqParams, type GateParams, type LimiterParams, type StripState } from "../types";
import { ipc, type Target } from "../ipc";
import { ingestFrame, setWindowVisible } from "./meters";

/** Values dragged continuously; the engine answers them late or not at all. */
type HeldField = "gainDb" | "gate" | "comp" | "eq" | "limiter";
const HOLD_MS = 700;

class MixerStore {
  apps = $state<AppRoute[]>([]);
  strips = $state<StripState[]>([]);
  buses = $state<BusState[]>([]);
  devices = $state<DeviceInfo[]>([]);
  profileName = $state("Default");
  profiles = $state<string[]>([]);
  takeDefaultOutput = $state(false);
  volumeDevice = $state<string | null>(null);
  ready = $state(false);
  error = $state<string | null>(null);

  anySolo = $derived(this.strips.some((s) => s.solo));

  /** Per-target pending gain send (rAF-throttled). */
  #pendingGain = new Map<string, { target: Target; db: number }>();
  #flushScheduled = false;
  /** What was changed here a moment ago, by target and field: a state that was
   *  already on its way (or answers another device's change) must not undo it. */
  #edited = new Map<string, number>();
  /** Targets with an active drag: incoming backend echoes are ignored for these. */
  #dragging = new Set<string>();

  async init(): Promise<void> {
    ipc.onMeters((frame) =>
      ingestFrame(
        frame,
        this.strips.map((x) => x.id),
        this.buses.map((x) => x.id),
      ),
    );
    ipc.onWindowVisible(setWindowVisible);
    // The engine builds its PipeWire graph asynchronously at startup, which
    // can take a while (no sound card yet): the first state then arrives as
    // an event, so listen before asking.
    ipc.onStateChanged((state) => this.#apply(state, true));
    while (!this.ready) {
      try {
        this.#apply(await ipc.getState());
      } catch {
        await new Promise((r) => setTimeout(r, 1000));
      }
    }
  }

  #apply(s: AppState, guardEdits = false): void {
    // Another profile's values are never "ours", however recent the edit.
    if (guardEdits && s.profileName === this.profileName) this.#keepEdits(s);
    else this.#edited.clear();
    this.strips = s.strips;
    this.buses = s.buses;
    // Rust sends CH_NULL (u32::MAX) for an unlinked side; TS uses null.
    for (const t of [...this.strips, ...this.buses]) {
      if (t.channels && t.channels !== null) {
        t.channels = [t.channels[0] === CH_NULL ? null : t.channels[0], t.channels[1] === CH_NULL ? null : t.channels[1]];
      }
    }
    this.devices = s.devices;
    this.profileName = s.profileName;
    this.apps = s.apps ?? [];
    this.profiles = s.profiles ?? [s.profileName];
    this.takeDefaultOutput = s.takeDefaultOutput;
    this.volumeDevice = s.volumeDevice ?? null;
    this.ready = true;
    this.error = null;
  }

  #touch(target: Target, field: HeldField): void {
    this.#edited.set(`${targetKey(target)}:${field}`, Date.now());
  }

  /** Put dragged gains and fresh edits into an incoming state. */
  #keepEdits(s: AppState): void {
    const held = [...this.#dragging].map((key) => `${key}:gainDb`);
    for (const [key, at] of this.#edited) {
      if (Date.now() - at < HOLD_MS) held.push(key);
      else this.#edited.delete(key);
    }
    for (const key of held) {
      const [kind, id, field] = key.split(":") as [string, string, HeldField];
      const mine = this.#find(keyToTarget(`${kind}:${id}`));
      const theirs = kind === "s" ? s.strips.find((x) => x.id === Number(id)) : s.buses.find((x) => x.id === id);
      if (mine && theirs && field in mine) Object.assign(theirs, { [field]: $state.snapshot(mine)[field as "gainDb"] });
    }
  }

  setMicsMute(mute: boolean): void {
    for (const s of this.strips) if (s.kind === "hardware") s.mute = mute;
    void ipc.setMicsMute(mute);
  }

  setVolumeDevice(node: string | null): void {
    this.volumeDevice = node;
    void ipc.setVolumeDevice(node);
  }

  #find(t: Target): StripState | BusState | undefined {
    return "strip" in t ? this.strips.find((s) => s.id === t.strip) : this.buses.find((b) => b.id === t.bus);
  }

  strip(id: number): StripState | undefined {
    return this.strips.find((s) => s.id === id);
  }

  bus(id: BusId): BusState | undefined {
    return this.buses.find((b) => b.id === id);
  }

  beginGainDrag(target: Target): void {
    this.#dragging.add(targetKey(target));
  }

  endGainDrag(target: Target): void {
    this.#dragging.delete(targetKey(target));
    this.#flushGains();
  }

  setGain(target: Target, db: number): void {
    const o = this.#find(target);
    if (o) o.gainDb = db;
    this.#touch(target, "gainDb");
    this.#pendingGain.set(targetKey(target), { target, db });
    if (!this.#flushScheduled) {
      this.#flushScheduled = true;
      requestAnimationFrame(() => this.#flushGains());
    }
  }

  #flushGains(): void {
    this.#flushScheduled = false;
    for (const { target, db } of this.#pendingGain.values()) void ipc.setGain(target, db);
    this.#pendingGain.clear();
  }

  setMute(target: Target, mute: boolean): void {
    const o = this.#find(target);
    if (o) o.mute = mute;
    void ipc.setMute(target, mute);
  }

  setSolo(stripId: number, solo: boolean): void {
    const s = this.strip(stripId);
    if (s) s.solo = solo;
    void ipc.setSolo(stripId, solo);
  }

  setRoute(stripId: number, bus: BusId, on: boolean): void {
    const s = this.strip(stripId);
    if (s) s.routes[bus] = on;
    void ipc.setRoute(stripId, bus, on);
  }

  setGateParams(stripId: number, params: GateParams): void {
    const s = this.strip(stripId);
    if (s) s.gate = params;
    this.#touch({ strip: stripId }, "gate");
    void ipc.setGateParams(stripId, params);
  }

  setCompParams(stripId: number, params: CompParams): void {
    const s = this.strip(stripId);
    if (s) s.comp = params;
    this.#touch({ strip: stripId }, "comp");
    void ipc.setCompParams(stripId, params);
  }

  setEqParams(stripId: number, params: EqParams): void {
    const s = this.strip(stripId);
    if (s) s.eq = params;
    this.#touch({ strip: stripId }, "eq");
    void ipc.setEqParams(stripId, params);
  }

  setBusEqParams(bus: BusId, params: EqParams): void {
    const b = this.bus(bus);
    if (b) b.eq = params;
    this.#touch({ bus }, "eq");
    void ipc.setBusEqParams(bus, params);
  }

  setLimiterParams(bus: BusId, params: LimiterParams): void {
    const b = this.bus(bus);
    if (b) b.limiter = params;
    this.#touch({ bus }, "limiter");
    void ipc.setLimiterParams(bus, params);
  }

  setStripDevice(stripId: number, hwKey: string, channels?: ChannelPair): void {
    const s = this.strip(stripId);
    if (s) {
      s.hwKey = hwKey;
      if (channels !== undefined) s.channels = channels;
    }
    void ipc.setStripDevice(stripId, hwKey, channels);
  }

  setBusTarget(bus: BusId, hwKey: string, channels?: ChannelPair): void {
    const b = this.bus(bus);
    if (b) {
      b.targetHwKey = hwKey;
      if (channels !== undefined) b.channels = channels;
    }
    void ipc.setBusTarget(bus, hwKey, channels);
  }

  rename(target: Target, label: string): void {
    const clean = label.trim();
    const o = this.#find(target);
    if (!o || !clean || clean === o.label) return;
    o.label = clean;
    void ipc.rename(target, clean);
  }

  loadProfile(name: string): void {
    if (name === this.profileName) return;
    void ipc.loadProfile(name);
  }

  saveProfileAs(name: string): void {
    const clean = name.trim();
    if (!clean || clean === this.profileName) return;
    void ipc.saveProfileAs(clean);
  }

  deleteProfile(name: string): void {
    if (name === this.profileName) return;
    this.profiles = this.profiles.filter((p) => p !== name);
    void ipc.deleteProfile(name);
  }

  addStrip(kind: StripKind): void {
    void ipc.addStrip(kind);
  }

  removeStrip(stripId: number): void {
    this.strips = this.strips.filter((s) => s.id !== stripId);
    void ipc.removeStrip(stripId);
  }

  addBus(hardware: boolean): void {
    void ipc.addBus(hardware);
  }

  removeBus(bus: BusId): void {
    this.buses = this.buses.filter((b) => b.id !== bus);
    void ipc.removeBus(bus);
  }

  setAppStrip(name: string, strip: number | null): void {
    void ipc.setAppStrip(name, strip, this.profileName);
  }

  setDefaultOutput(on: boolean): void {
    this.takeDefaultOutput = on;
    void ipc.setDefaultOutput(on);
  }
}

function targetKey(t: Target): string {
  return "strip" in t ? `s:${t.strip}` : `b:${t.bus}`;
}

function keyToTarget(key: string): Target {
  const [kind, id] = key.split(":");
  return kind === "s" ? { strip: Number(id) } : { bus: id as BusId };
}

export const mixer = new MixerStore();
