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

/** Changes of one control this close together are one step back. */
const MERGE_MS = 1000;
const MAX_STEPS = 50;
interface Step {
  /** The control; null: every change is a step of its own (switches). */
  key: string | null;
  label: string;
  at: number;
  back: () => void;
}

class MixerStore {
  apps = $state<AppRoute[]>([]);
  strips = $state<StripState[]>([]);
  buses = $state<BusState[]>([]);
  devices = $state<DeviceInfo[]>([]);
  profileName = $state("Default");
  profiles = $state<string[]>([]);
  takeDefaultOutput = $state(false);
  volumeDevice = $state<string | null>(null);
  denoiseMissing = $state(false);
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

  /** What was changed here, newest last, for `undo`. */
  #steps: Step[] = [];
  #undoing = false;
  canUndo = $state(false);

  /** Remember how to take back a change that is about to be made. */
  #record(target: Target | null, what: string, back: () => void, control = false): void {
    if (this.#undoing) return;
    const channel = target && this.#find(target);
    const key = control && target ? `${targetKey(target)}:${what}` : null;
    const last = this.#steps[this.#steps.length - 1];
    const now = Date.now();
    if (key && last?.key === key && (now - last.at < MERGE_MS || this.#dragging.has(targetKey(target!)))) {
      last.at = now;
      return;
    }
    this.#steps.push({ key, label: channel ? `${channel.label}: ${what}` : what, at: now, back });
    if (this.#steps.length > MAX_STEPS) this.#steps.shift();
    this.canUndo = true;
  }

  /** Take back the last change made here. Returns what it was. */
  undo(): string | null {
    const step = this.#steps.pop();
    this.canUndo = this.#steps.length > 0;
    if (!step) return null;
    this.#undoing = true;
    try {
      step.back();
    } finally {
      this.#undoing = false;
    }
    return step.label;
  }

  #forgetSteps(): void {
    this.#steps = [];
    this.canUndo = false;
  }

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
    // The steps belong to the profile they were made in.
    if (s.profileName !== this.profileName) this.#forgetSteps();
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
    this.denoiseMissing = s.denoiseMissing ?? false;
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
    const was = this.strips.filter((s) => s.kind === "hardware").map((s) => [s.id, s.mute] as const);
    this.#record(null, "microphones mute", () => was.forEach(([strip, m]) => this.setMute({ strip }, m)));
    for (const s of this.strips) if (s.kind === "hardware") s.mute = mute;
    void ipc.setMicsMute(mute);
  }

  setVolumeDevice(node: string | null): void {
    const was = this.volumeDevice;
    this.#record(null, "volume keys", () => this.setVolumeDevice(was));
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
    if (o) {
      const was = o.gainDb;
      this.#record(target, "volume", () => this.setGain(target, was), true);
      o.gainDb = db;
    }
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
    if (o) {
      const was = o.mute;
      this.#record(target, "mute", () => this.setMute(target, was));
      o.mute = mute;
    }
    void ipc.setMute(target, mute);
  }

  setSolo(stripId: number, solo: boolean): void {
    const s = this.strip(stripId);
    if (s) {
      const was = s.solo;
      this.#record({ strip: stripId }, "solo", () => this.setSolo(stripId, was));
      s.solo = solo;
    }
    void ipc.setSolo(stripId, solo);
  }

  setDenoise(stripId: number, on: boolean): void {
    const s = this.strip(stripId);
    if (s) {
      const was = s.denoise;
      this.#record({ strip: stripId }, "noise suppression", () => this.setDenoise(stripId, was));
      s.denoise = on;
    }
    void ipc.setDenoise(stripId, on);
  }

  setRoute(stripId: number, bus: BusId, on: boolean): void {
    const s = this.strip(stripId);
    if (s) {
      const was = !!s.routes[bus];
      this.#record({ strip: stripId }, `route to ${bus}`, () => this.setRoute(stripId, bus, was));
      s.routes[bus] = on;
    }
    void ipc.setRoute(stripId, bus, on);
  }

  setGateParams(stripId: number, params: GateParams): void {
    const s = this.strip(stripId);
    if (s) {
      const was = $state.snapshot(s.gate);
      this.#record({ strip: stripId }, "gate", () => this.setGateParams(stripId, was), true);
      s.gate = params;
    }
    this.#touch({ strip: stripId }, "gate");
    void ipc.setGateParams(stripId, params);
  }

  setCompParams(stripId: number, params: CompParams): void {
    const s = this.strip(stripId);
    if (s) {
      const was = $state.snapshot(s.comp);
      this.#record({ strip: stripId }, "compressor", () => this.setCompParams(stripId, was), true);
      s.comp = params;
    }
    this.#touch({ strip: stripId }, "comp");
    void ipc.setCompParams(stripId, params);
  }

  setEqParams(stripId: number, params: EqParams): void {
    const s = this.strip(stripId);
    if (s) {
      const was = $state.snapshot(s.eq);
      this.#record({ strip: stripId }, "EQ", () => this.setEqParams(stripId, was), true);
      s.eq = params;
    }
    this.#touch({ strip: stripId }, "eq");
    void ipc.setEqParams(stripId, params);
  }

  setBusEqParams(bus: BusId, params: EqParams): void {
    const b = this.bus(bus);
    if (b) {
      const was = $state.snapshot(b.eq);
      this.#record({ bus }, "EQ", () => this.setBusEqParams(bus, was), true);
      b.eq = params;
    }
    this.#touch({ bus }, "eq");
    void ipc.setBusEqParams(bus, params);
  }

  setLimiterParams(bus: BusId, params: LimiterParams): void {
    const b = this.bus(bus);
    if (b) {
      const was = $state.snapshot(b.limiter);
      this.#record({ bus }, "limiter", () => this.setLimiterParams(bus, was), true);
      b.limiter = params;
    }
    this.#touch({ bus }, "limiter");
    void ipc.setLimiterParams(bus, params);
  }

  setStripDevice(stripId: number, hwKey: string, channels?: ChannelPair): void {
    const s = this.strip(stripId);
    if (s) {
      const [key, ch] = [s.hwKey, $state.snapshot(s.channels) ?? null];
      if (key) this.#record({ strip: stripId }, "input device", () => this.setStripDevice(stripId, key, ch));
      s.hwKey = hwKey;
      if (channels !== undefined) s.channels = channels;
    }
    void ipc.setStripDevice(stripId, hwKey, channels);
  }

  setBusTarget(bus: BusId, hwKey: string, channels?: ChannelPair): void {
    const b = this.bus(bus);
    if (b) {
      const [key, ch] = [b.targetHwKey, $state.snapshot(b.channels) ?? null];
      if (key) this.#record({ bus }, "output device", () => this.setBusTarget(bus, key, ch));
      b.targetHwKey = hwKey;
      if (channels !== undefined) b.channels = channels;
    }
    void ipc.setBusTarget(bus, hwKey, channels);
  }

  rename(target: Target, label: string): void {
    const clean = label.trim();
    const o = this.#find(target);
    if (!o || !clean || clean === o.label) return;
    const was = o.label;
    this.#record(target, "name", () => this.rename(target, was));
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
    const was = this.apps.find((a) => a.name === name)?.strip ?? null;
    this.#record(null, `${name}: app routing`, () => this.setAppStrip(name, was));
    void ipc.setAppStrip(name, strip, this.profileName);
  }

  setDefaultOutput(on: boolean): void {
    const was = this.takeDefaultOutput;
    this.#record(null, "DEFAULT OUT", () => this.setDefaultOutput(was));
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
