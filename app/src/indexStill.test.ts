import { describe, expect, it } from "vitest";
import { isStill, stillText } from "./indexStill";

describe("indexing standing still", () => {
  it("is still when paused or held for the index hours", () => {
    expect(isStill({ paused: false, heldUntil: null })).toBe(false);
    expect(isStill({ paused: true, heldUntil: null })).toBe(true);
    expect(isStill({ paused: false, heldUntil: "01:00" })).toBe(true);
  });
  it("says a pause first, then when the hours begin", () => {
    expect(stillText({ paused: true, heldUntil: "01:00" })).toBe("已暂停");
    expect(stillText({ paused: false, heldUntil: "01:00" })).toBe("等待索引时段，01:00 开始");
    expect(stillText({ paused: false, heldUntil: "01:00" }, true)).toBe("01:00 开始");
    expect(stillText({ paused: false, heldUntil: null })).toBeNull();
  });
});
