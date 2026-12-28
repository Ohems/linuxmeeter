import { describe, expect, it } from "vitest";
import type { AppRoute } from "../types";
import { appRows, filterRows, stripOption } from "./appRoutes";

const strips = [{ id: 3, label: "Music" }, { id: 5, label: "Chat" }];
const base: AppRoute = {
  name: "Web Player", strip: 3, playing: true, targets: ["Speakers", "Music"], streams: 3, onStrip: 2,
};

describe("app routing", () => {
  it("counts exact streams on one row and preserves case and spacing in separate routing keys", () => {
    const rows = appRows([
      { ...base, name: " WEB  PLAYER ", playing: false, streams: 0, onStrip: 0, targets: [] },
      base, { ...base, name: "Browser", strip: null },
    ], strips);
    expect(filterRows(rows, "", "Shared")).toHaveLength(3);
    expect(filterRows(rows, "web player", "Shared").map((r) => r.app.name))
      .toEqual(["Web Player", " WEB  PLAYER "]);
    expect(filterRows(rows, "", "Open")).toHaveLength(2);
    expect(filterRows(rows, "", "Saved")).toHaveLength(2);
    expect(filterRows(rows, "speakers", "Off route").map((r) => r.app)).toEqual([base]);
  });

  it("finds unlinked streams by destination, and missing rules even for closed apps", () => {
    const rows = appRows([
      { ...base, targets: [], onStrip: 0 },
      { ...base, name: "Retired", playing: false, targets: [], strip: 100 },
    ], strips);
    expect(appRows([base], [{ ...strips[0]!, online: false }])[0]?.missing).toBe(true);
    expect(filterRows(rows, " Music ", "Off route")).toHaveLength(1);
    expect(filterRows(rows, "retired", "Off route")[0]).toMatchObject({ missing: true, mismatch: false });
  });

  it("never infers a mismatch from labels or missing statistics", () => {
    const rows = appRows([
      { ...base, targets: ["Music"], onStrip: 3 },
      { name: "Old", playing: true, strip: 3, targets: ["Other name"] },
    ], strips);
    expect(filterRows(rows, "", "Off route")).toEqual([]);
    expect(stripOption(strips[0]!, strips)).toBe("Music");
    expect(stripOption(strips[0]!, [...strips, { id: 6, label: "Music" }])).toBe("Music · #3");
  });
});
