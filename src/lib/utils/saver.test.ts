import { describe, expect, it } from "vitest";
import { readSaver, SAVER_DEFAULTS, shadeAt, shift } from "./saver";

describe("screen saver", () => {
  it("is off until switched on, and survives damaged storage", () => {
    for (const bad of [null, "", "{", "null", "7", '{"look":"disco","delay":3,"light":9,"on":"yes"}'])
      expect(readSaver(bad)).toEqual(SAVER_DEFAULTS);
    expect(SAVER_DEFAULTS.on).toBe(false);
    const mine = { on: true, look: "shade", delay: 600, light: 0.25 };
    expect(readSaver(JSON.stringify(mine))).toEqual(mine);
  });

  it("moves the picture in small steps and stays near its place", () => {
    const at = Array.from({ length: 25 }, (_, m) => shift(m * 60_000));
    expect(at[24]).toEqual(at[0]);
    for (let i = 1; i < at.length; i++) {
      const [a, b] = [at[i - 1]!, at[i]!];
      expect(Math.max(Math.abs(b[0] - a[0]), Math.abs(b[1] - a[1]))).toBeLessThanOrEqual(2);
      expect(Math.abs(b[0])).toBeLessThanOrEqual(6);
      expect(Math.abs(b[1])).toBeLessThanOrEqual(3);
    }
  });

  it("takes the shadow from one side out of the other", () => {
    expect(shadeAt(0)).toBeCloseTo(-0.6);
    expect(shadeAt(299_999)).toBeCloseTo(1);
  });
});
