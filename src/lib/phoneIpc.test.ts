import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { expandIs, gapFallback } from "../../vite.phone.config";
import type { Ipc } from "./ipc";

// The simulated backend, imported along the way, reads the address at once.
vi.hoisted(() => Object.assign(globalThis, { window: globalThis, location: { search: "", host: "" } }));
const { coalescer, newerPage, phoneIpc } = await import("./phoneIpc");

describe("coalescer", () => {
  beforeEach(() => void vi.useFakeTimers());
  afterEach(() => void vi.useRealTimers());

  it("sends the first value at once and the last one always", () => {
    const sent: object[] = [];
    const later = coalescer((c) => sent.push(c), 40);
    for (let v = 1; v <= 5; v++) later("gain", { v });
    expect(sent).toEqual([{ v: 1 }]);
    vi.advanceTimersByTime(40);
    expect(sent).toEqual([{ v: 1 }, { v: 5 }]);
    vi.advanceTimersByTime(400);
    expect(sent).toHaveLength(2);
  });

  it("keeps controls apart", () => {
    const sent: object[] = [];
    const later = coalescer((c) => sent.push(c), 40);
    later("a", { a: 1 });
    later("a", { a: 2 });
    later("b", { b: 1 });
    vi.advanceTimersByTime(40);
    expect(sent).toEqual([{ a: 1 }, { a: 2 }, { b: 1 }]);
  });
});

/** The shapes `ClientCmd` in src-tauri/src/remote.rs reads. */
describe("phoneIpc", () => {
  class FakeSocket {
    static OPEN = 1;
    static last: FakeSocket;
    readyState = 1;
    sent: unknown[] = [];
    onmessage?: (e: { data: string }) => void;
    constructor(readonly url: string) {
      FakeSocket.last = this;
    }
    send(m: string) {
      this.sent.push(JSON.parse(m));
    }
  }
  let ipc: Ipc;
  beforeEach(() => {
    vi.stubGlobal("WebSocket", FakeSocket);
    vi.stubGlobal("location", { host: "pc.local:8723", search: "?k=a%26b" });
    vi.stubGlobal("document", { hidden: false, addEventListener: () => {}, documentElement: { dataset: {} } });
    ipc = phoneIpc();
  });
  afterEach(() => void vi.unstubAllGlobals());

  it("connects with the key from the address", () => {
    expect(FakeSocket.last.url).toBe("ws://pc.local:8723/ws?k=a%26b");
  });

  it("sends the commands the computer understands", () => {
    void ipc.setGain({ strip: 3 }, -6);
    void ipc.setGain({ bus: "A1" }, -Infinity);
    void ipc.setRoute(1, "B1", true);
    void ipc.setStripDevice(1, "alsa_input.x", [2, null]);
    void ipc.setUiSetting({ theme: "console" });
    const [gain, route, device, set] = FakeSocket.last.sent;
    expect(gain).toEqual({ cmd: "gain", target: { strip: 3 }, db: -6 });
    expect(route).toEqual({ cmd: "route", strip: 1, bus: "B1", on: true });
    expect(device).toEqual({ cmd: "stripDevice", strip: 1, hwKey: "alsa_input.x", channels: [2, 0xffffffff] });
    expect(set).toEqual({ cmd: "set", setting: { theme: "console" } });
  });

  it("refuses what stays on the computer", async () => {
    await expect(ipc.checkUpdate("stable")).rejects.toThrow("only on the computer");
  });

  it("waits for the first state", async () => {
    const state = { profileName: "TV" };
    const got = ipc.getState();
    FakeSocket.last.onmessage?.({ data: JSON.stringify({ type: "state", state }) });
    await expect(got).resolves.toEqual(state);
  });
});

describe("a new version of the page", () => {
  it("is loaded once, with the key", () => {
    expect(newerPage("old", "new", "?k=a%26b")).toBe("/?k=a%26b&v=new");
    expect(newerPage("old", "new", "?k=x&v=older")).toBe("/?k=x&v=new");
    expect(newerPage("old", "new", "?k=x&v=new")).toBeNull();
  });
  it("is not looked for without reason", () => {
    expect(newerPage("same", "same", "?k=x")).toBeNull();
    expect(newerPage(undefined, "new", "?k=x")).toBeNull();
  });
});

describe("styles for iOS 12", () => {
  it("writes :is() out", () => {
    expect(expandIs(".a .b")).toEqual([".a .b"]);
    expect(expandIs("x:is(.b, .c:not(.d, .e)) i")).toEqual(["x.b i", "x.c:not(.d, .e) i"]);
    expect(expandIs(":is(.a, .b) :is(i, u)")).toHaveLength(4);
  });

  it("turns a flex gap into a margin, and leaves grids alone", () => {
    const d = (o: Record<string, string>) => gapFallback(Object.entries(o).map(([prop, value]) => ({ prop, value })));
    expect(d({ display: "flex", gap: "4px" })).toEqual({ prop: "margin-left", value: "4px" });
    expect(d({ display: "flex", gap: "2px 6px", "flex-direction": "column" })).toEqual({ prop: "margin-top", value: "2px" });
    expect(d({ display: "grid", gap: "4px" })).toBeNull();
  });
});
