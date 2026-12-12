import { describe, expect, it } from "vitest";
import type { Overview } from "./api";
import { sameOverview } from "./useIndexState";

const base: Overview = { empty: false, progress: null, storage: null, files: 12, bytes: 3400 };

describe("sameOverview", () => {
  it("sees a storage problem appear, change and go even when nothing else changes", () => {
    const full = { ...base, storage: { freeBytes: 180_000_000, needBytes: 268_435_456, autoLeft: 3 } };
    expect(sameOverview(base, { ...base })).toBe(true);
    expect(sameOverview(base, full)).toBe(false);
    expect(sameOverview(full, { ...full, storage: { ...full.storage, autoLeft: 2 } })).toBe(false);
    expect(sameOverview(full, { ...full, storage: { ...full.storage } })).toBe(true);
    expect(sameOverview(full, base)).toBe(false);
  });
});
