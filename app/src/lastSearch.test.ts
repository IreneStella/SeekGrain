import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { KEEP_LAST_SEARCH_MS, LastSearch } from "./lastSearch";

describe("LastSearch (controlled clocks)", () => {
  let wall = 0;
  let monotonic = 0;
  const clock = { wall: () => wall, monotonic: () => monotonic };
  const pass = (ms: number) => {
    wall += ms;
    monotonic += ms;
    vi.advanceTimersByTime(ms);
  };

  beforeEach(() => {
    vi.useFakeTimers();
    wall = 1_700_000_000_000;
    monotonic = 10_000;
  });
  afterEach(() => vi.useRealTimers());

  it("gives the words back soon after, once", () => {
    const last = new LastSearch(clock);
    last.keep("  销售额 ");
    pass(KEEP_LAST_SEARCH_MS - 1);
    expect(last.take()).toBe("销售额");
    expect(last.take()).toBe("");
  });

  it("drops the words when their time is up, while the widget stays hidden", () => {
    const last = new LastSearch(clock);
    last.keep("报价单");
    pass(KEEP_LAST_SEARCH_MS - 1);
    expect(last.holds()).toBe(true);
    pass(1);
    expect(last.holds()).toBe(false);
    expect(last.take()).toBe("");
  });

  it("checks the age on coming back even if the timer ran late (a hidden page)", () => {
    const last = new LastSearch(clock);
    last.keep("合同");
    // The clocks move on, the timer doesn't get to run.
    wall += KEEP_LAST_SEARCH_MS;
    monotonic += KEEP_LAST_SEARCH_MS;
    expect(last.holds()).toBe(true);
    expect(last.take()).toBe("");
  });

  it("counts the time the computer slept (the wall clock moves on, the monotonic one may not)", () => {
    const last = new LastSearch(clock);
    last.keep("发票");
    wall += 8 * 3600_000;
    monotonic += 1000;
    expect(last.take()).toBe("");
  });

  it("drops the words when the wall clock was set back", () => {
    const last = new LastSearch(clock);
    last.keep("发票");
    wall -= 60_000;
    monotonic += 1000;
    expect(last.take()).toBe("");
  });

  it("keeps nothing for nothing typed, and the newest words replace older ones with a new timer", () => {
    const last = new LastSearch(clock);
    last.keep("   ");
    expect(last.holds()).toBe(false);
    last.keep("first");
    pass(KEEP_LAST_SEARCH_MS - 1000);
    last.keep("second");
    pass(2000);
    expect(last.holds()).toBe(true);
    expect(last.take()).toBe("second");
  });

  it("forget drops the words and the timer", () => {
    const last = new LastSearch(clock);
    last.keep("x");
    last.forget();
    expect(vi.getTimerCount()).toBe(0);
    expect(last.take()).toBe("");
  });
});
