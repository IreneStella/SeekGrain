import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { FadingNotice, NOTICE_MS, type Notice } from "./fadingNotice";

describe("FadingNotice", () => {
  let seen: (Notice<string> | null)[];
  let notices: FadingNotice<string>;
  beforeEach(() => {
    vi.useFakeTimers();
    seen = [];
    notices = new FadingNotice<string>((notice) => seen.push(notice));
  });
  afterEach(() => vi.useRealTimers());
  const shown = () => seen[seen.length - 1];

  it("takes a plain confirmation away after about four seconds", () => {
    notices.show("已添加“照片”，开始索引。", false);
    vi.advanceTimersByTime(NOTICE_MS - 1);
    expect(shown()?.value).toBe("已添加“照片”，开始索引。");
    vi.advanceTimersByTime(1);
    expect(shown()).toBeNull();
  });

  it("keeps a notice that needs attention until it is closed", () => {
    const id = notices.show("“系统”未添加。", true);
    vi.advanceTimersByTime(60_000);
    expect(shown()?.value).toBe("“系统”未添加。");
    notices.close(id);
    expect(shown()).toBeNull();
  });

  it("starts the time again for each new notice, and the old timer doesn't take the new one away", () => {
    notices.show("first", false);
    vi.advanceTimersByTime(3000);
    notices.show("second", false);
    vi.advanceTimersByTime(3000);
    expect(shown()?.value).toBe("second");
    vi.advanceTimersByTime(1000);
    expect(shown()).toBeNull();
  });

  it("lets an attention notice replace a plain one, and the plain one's timer is stopped", () => {
    notices.show("plain", false);
    notices.show("refused", true);
    vi.advanceTimersByTime(NOTICE_MS * 3);
    expect(shown()?.value).toBe("refused");
  });

  it("ignores a late close for a notice already replaced", () => {
    const first = notices.show("first", true);
    notices.show("second", true);
    notices.close(first);
    expect(shown()?.value).toBe("second");
  });

  it("reports nothing once disposed (the component is gone), and no timer fires after", () => {
    notices.show("plain", false);
    const before = seen.length;
    notices.dispose();
    vi.advanceTimersByTime(NOTICE_MS * 2);
    notices.show("late answer", false);
    expect(seen.length).toBe(before);
    expect(vi.getTimerCount()).toBe(0);
  });
  it("tells which notice is shown now", () => {
    const notices = new FadingNotice<string>(() => {}, NOTICE_MS);
    expect(notices.shown).toBeNull();
    notices.show("kept", true);
    expect(notices.shown?.value).toBe("kept");
    notices.close();
    expect(notices.shown).toBeNull();
  });
});
