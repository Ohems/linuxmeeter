import { describe, expect, it } from "vitest";
import { intent, wheelStep } from "./vdrag";

describe("the wheel over a control", () => {
  const step = (deltaX: number, deltaY: number, shiftKey = false) => wheelStep({ deltaX, deltaY, shiftKey });
  it("steps up and down", () => {
    expect(step(0, -12)).toBe(1);
    expect(step(2, 12)).toBe(-1);
  });
  it("leaves sideways gestures to the scroller", () => {
    expect(step(12, 0)).toBe(0);
    expect(step(12, 3)).toBe(0);
    expect(step(0, 0)).toBe(0);
  });
  it("stays fine when Shift turns the wheel sideways", () => {
    expect(step(-12, 0, true)).toBe(1);
    expect(step(12, 0, true)).toBe(-1);
  });
});

describe("a finger on a control", () => {
  it("waits for a direction", () => expect(intent(4, 4)).toBe("wait"));
  it("drags along it", () => {
    expect(intent(-20, 3)).toBe("drag");
    expect(intent(20, 10)).toBe("drag");
  });
  it("scrolls across it, also at an angle", () => {
    expect(intent(2, 30)).toBe("scroll");
    expect(intent(15, 14)).toBe("scroll");
  });
});
