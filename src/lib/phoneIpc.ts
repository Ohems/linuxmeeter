/** The phone page's backend: the WebSocket of src-tauri/src/remote.rs.
 *
 * The commands mirror `ClientCmd` there; change both together. Only what a
 * phone may do exists here, everything else is refused on both sides.
 */
import { toWire, type Ipc, type UiSettings } from "./ipc";
import type { AppState, MeterFrame } from "./types";
import { gainToWire } from "./utils/db";

/** Whether the computer is there, for the page's banner. */
export type LinkState = "connecting" | "open" | "lost";

interface Link {
  /** The computer's own name on the local network, if it answers to one. */
  localName: string | null;
  state: LinkState;
}
const linkSubs = new Set<(l: Link) => void>();
let link: Link = { localName: null, state: "connecting" };
export function onLink(cb: (l: Link) => void): () => void {
  linkSubs.add(cb);
  cb(link);
  return () => linkSubs.delete(cb);
}
function setLink(change: Partial<Link>): void {
  link = { ...link, ...change };
  linkSubs.forEach((cb) => cb(link));
}

export const pairingKey = (): string => new URLSearchParams(location.search).get("k") ?? "";

/** Continuous controls send at most this often; the last value always goes out. */
const EVERY_MS = 40;

/** Collects commands per control, so a drag sends ~25 a second and not 60. */
export function coalescer(send: (cmd: object) => void, everyMs = EVERY_MS): (key: string, cmd: object) => void {
  const pending = new Map<string, object>();
  let timer: ReturnType<typeof setTimeout> | undefined;
  const flush = () => {
    timer = undefined;
    if (pending.size === 0) return;
    pending.forEach((cmd) => send(cmd));
    pending.clear();
    timer = setTimeout(flush, everyMs);
  };
  return (key, cmd) => {
    pending.set(key, cmd);
    if (timer === undefined) flush();
  };
}

type Message =
  | { type: "state"; state: AppState }
  | { type: "settings"; settings: UiSettings; localName: string | null; page?: string }
  | { type: "pong" }
  | { type: "meters"; frame: MeterFrame };

/** The computer serves another version of this page than the one that is open:
 *  where to load it from, or null if this is it. The address then says which
 *  one it should be, so a phone that gets the old one again does not loop. */
export function newerPage(mine: string | undefined, served: string | undefined, search: string): string | null {
  if (!mine || !served || mine === served) return null;
  const query = new URLSearchParams(search);
  if (query.get("v") === served) return null;
  return `/?k=${encodeURIComponent(query.get("k") ?? "")}&v=${served}`;
}

/** Load the page anew under an address no cache has seen. */
export function reloadPage(): void {
  location.replace(`/?k=${encodeURIComponent(pairingKey())}&v=${Date.now()}`);
}

/** Silent this long: ask for a sign of life. Meters normally come all the time. */
const ASK_MS = 2500;
/** Silent this long: the connection is dead, whatever the browser says. */
const DEAD_MS = 7000;

export function phoneIpc(): Ipc {
  const states = new Set<(s: AppState) => void>();
  const settings = new Set<(s: UiSettings) => void>();
  const meters = new Set<(f: MeterFrame) => void>();
  let lastState: AppState | null = null;
  let lastSettings: UiSettings | null = null;

  let ws: WebSocket | null = null;
  let retry = 500;
  let heard = Date.now();
  let timer: ReturnType<typeof setTimeout> | undefined;

  const send = (cmd: object): Promise<void> => {
    if (ws?.readyState === WebSocket.OPEN) ws.send(JSON.stringify(cmd));
    return Promise.resolve();
  };
  const later = coalescer(send);
  const drag = (key: string, cmd: object): Promise<void> => {
    later(key, cmd);
    return Promise.resolve();
  };

  function receive(msg: Message): void {
    heard = Date.now();
    if (msg.type === "pong") return;
    if (msg.type === "meters") meters.forEach((cb) => cb(msg.frame));
    else if (msg.type === "state") {
      lastState = msg.state;
      states.forEach((cb) => cb(msg.state));
    } else {
      const newer = newerPage(document.documentElement.dataset.page, msg.page, location.search);
      if (newer) return location.replace(newer);
      lastSettings = msg.settings;
      setLink({ localName: msg.localName });
      settings.forEach((cb) => cb(msg.settings));
    }
  }

  /** Meters fall to silence instead of freezing at their last level. */
  function silence(): void {
    if (!lastState) return;
    const quiet = (n: number) => Array.from({ length: n }, () => [-90, -90, -90, -90]);
    const [s, b] = [lastState.strips.length, lastState.buses.length];
    const frame = { seq: 0, strips: quiet(s), buses: quiet(b), stripsPre: quiet(s), busesPre: quiet(b) };
    meters.forEach((cb) => cb(frame));
  }

  function connect(): void {
    clearTimeout(timer);
    if (ws && ws.readyState <= WebSocket.OPEN) return;
    const mine = new WebSocket(`ws://${location.host}/ws?k=${encodeURIComponent(pairingKey())}`);
    ws = mine;
    // An address nobody answers at can take a minute to fail by itself.
    const giveUp = setTimeout(() => mine.close(), 5000);
    mine.onopen = () => {
      clearTimeout(giveUp);
      retry = 500;
      heard = Date.now();
      setLink({ state: "open" });
    };
    mine.onmessage = (ev) => receive(JSON.parse(ev.data));
    mine.onclose = () => {
      clearTimeout(giveUp);
      if (ws !== mine) return;
      ws = null;
      setLink({ state: "lost" });
      silence();
      timer = setTimeout(connect, retry);
      retry = Math.min(retry * 2, 8000);
    };
  }
  connect();

  function restart(): void {
    retry = 500;
    const old = ws;
    ws = null;
    old?.close();
    connect();
  }

  // Phones cut the connection of a page in the background, sometimes without
  // telling it: start over when it comes back.
  let hiddenAt = 0;
  document.addEventListener("visibilitychange", () => {
    if (document.hidden) {
      hiddenAt = Date.now();
      return;
    }
    if (Date.now() - hiddenAt > 10_000) restart();
    else connect();
  });
  // An iPhone's home screen page is not told about either; it just stands
  // still and later goes on with a connection that is gone.
  setInterval(() => {
    if (ws?.readyState !== WebSocket.OPEN) return;
    const silent = Date.now() - heard;
    if (silent > DEAD_MS) restart();
    else if (silent > ASK_MS) void send({ cmd: "ping" });
  }, 1000);

  const desktopOnly = () => Promise.reject(new Error("only on the computer"));
  const never = () => () => {};
  const subscribe =
    <T>(set: Set<(v: T) => void>) =>
    (cb: (v: T) => void) => {
      set.add(cb);
      return () => set.delete(cb);
    };
  /** The value once it is there. */
  const first = <T>(now: () => T | null, set: Set<(v: T) => void>): Promise<T> =>
    new Promise((resolve) => {
      const have = now();
      if (have) return resolve(have);
      const once = (v: T) => {
        set.delete(once);
        resolve(v);
      };
      set.add(once);
    });

  return {
    getState: () => first(() => lastState, states),
    setGain: (target, db) => drag(`gain:${JSON.stringify(target)}`, { cmd: "gain", target, db: gainToWire(db) }),
    setMute: (target, mute) => send({ cmd: "mute", target, mute }),
    setMicsMute: (mute) => send({ cmd: "mics", mute }),
    setSolo: (strip, solo) => send({ cmd: "solo", strip, solo }),
    setDenoise: (strip, on) => send({ cmd: "denoise", strip, on }),
    setRoute: (strip, bus, on) => send({ cmd: "route", strip, bus, on }),
    setGateParams: (strip, params) => drag(`gate:${strip}`, { cmd: "gate", strip, params }),
    setCompParams: (strip, params) => drag(`comp:${strip}`, { cmd: "comp", strip, params }),
    setEqParams: (strip, params) => drag(`eq:${strip}`, { cmd: "eq", strip, params }),
    setLimiterParams: (bus, params) => drag(`lim:${bus}`, { cmd: "limiter", bus, params }),
    setBusEqParams: (bus, params) => drag(`eq:${bus}`, { cmd: "busEq", bus, params }),
    setStripDevice: (strip, hwKey, channels) => send({ cmd: "stripDevice", strip, hwKey, channels: toWire(channels) }),
    setBusTarget: (bus, hwKey, channels) => send({ cmd: "busTarget", bus, hwKey, channels: toWire(channels) }),
    setAppStrip: (app, strip, profile) => send({ cmd: "appStrip", app, strip, profile }),
    setDefaultOutput: (on) => send({ cmd: "defaultOutput", on }),
    rename: (target, label) => send({ cmd: "rename", target, label }),
    loadProfile: (name) => send({ cmd: "profile", name }),
    saveProfileAs: (name) => send({ cmd: "saveProfile", name }),
    deleteProfile: (name) => send({ cmd: "deleteProfile", name }),
    getUiSettings: () => first(() => lastSettings, settings),
    setUiSetting: (setting) => send({ cmd: "set", setting }),
    onUiSettings: subscribe(settings),
    setVolumeDevice: (node) => send({ cmd: "volumeDevice", node }),
    addStrip: (kind) => send({ cmd: "addStrip", kind }),
    removeStrip: (strip) => send({ cmd: "removeStrip", strip }),
    addBus: (hardware) => send({ cmd: "addBus", hardware }),
    removeBus: (bus) => send({ cmd: "removeBus", bus }),
    onMeters: subscribe(meters),
    onStateChanged: subscribe(states),
    onWindowVisible: never,

    getExePath: desktopOnly,
    getShortcuts: desktopOnly,
    setShortcut: desktopOnly,
    exportSettings: desktopOnly,
    importSettings: desktopOnly,
    onShortcutsChanged: never,
    getBuildInfo: desktopOnly,
    getUpdateChannel: desktopOnly,
    checkUpdate: desktopOnly,
    installUpdate: desktopOnly,
    onUpdateProgress: never,
    getUpdateOffer: desktopOnly,
    onUpdateOffer: never,
    dismissUpdate: desktopOnly,
    openReleasePage: desktopOnly,
    getClock: desktopOnly,
    dismissClock: desktopOnly,
    clockFix: desktopOnly,
    clockResetBuffers: desktopOnly,
    onClockProblem: never,
    getRemote: desktopOnly,
    setRemote: desktopOnly,
    newRemoteKey: desktopOnly,
  };
}
