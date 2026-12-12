import { describe, expect, it } from "vitest";
import { estimate, type Library } from "./ModelPresets";

const info: Library = {
  active: ["a","b"], default: ["a","b"], high: ["x","y"], q4: "4",
  entries: [], ocr: 0, missing_ocr: [],
  plan: [["a", 10, 8, 10], ["b", 20, 18, 20], ["x", 30, 30, 30], ["y", 50, 50, 50], ["ocr", 5, 4, 5]],
};
describe("model preparation", () => {
  it("quotes only the requested pair and shared OCR", () => {
    expect(estimate(info, info.default)).toEqual({ total: 35, net: 30, disk: 35, missing: true });
    expect(estimate(info, info.high)).toEqual({ total: 85, net: 84, disk: 85, missing: true });
  });
  it("accounts for compatible imports and a partial projection", () => {
    const lib: Library = { ...info, ocr: 3,
      entries: [{ slot: 0, hash: "4", kind: "Q4_K_M", bytes: 6 }],
      plan: [["y", 50, 27, 27], ["ocr", 5, 0, 0]] };
    expect(estimate(lib, ["4", "y"])).toEqual({ total: 61, disk: 27, net: 27, missing: true });
  });
});
