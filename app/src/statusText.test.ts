import { describe, expect, it } from "vitest";
import type { Entry, IndexStatus } from "./api";
import { statusColumnText, statusText } from "./components/StatusBadge";

const folder = (index: IndexStatus): Entry => ({
  name: "big",
  path: "D:\\test\\big",
  kind: "folder",
  category: null,
  readable: true,
  hasContents: true,
  index,
  queued: true,
  excludedHere: false,
  removable: true,
  size: null,
  modified: null,
});

describe("why a folder waits", () => {
  it("says the person's pause and the index hours apart", () => {
    expect(statusText(folder("paused"))).toBe("已暂停");
    expect(statusText(folder("waiting"))).toBe("等待索引时段");
    expect(statusColumnText(folder("waiting"))).toBe("等待索引时段");
  });
});
