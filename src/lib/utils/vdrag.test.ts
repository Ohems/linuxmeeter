import { describe, expect, it } from "vitest";
import { intent } from "./vdrag";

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
