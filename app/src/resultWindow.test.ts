import { describe, expect, it } from "vitest";
import { moveAmong, resultPrefix, resultWindow, rowTop, type Layout } from "./resultWindow";

const layout: Layout = { columns: 6, stride: 100, gap: 4 };

describe("resultWindow", () => {
  it("is clamped to the number of results", () => {
    const made = resultWindow(30, layout, 50_000, 50_400, 2);
    expect(made.end).toBe(30);
    expect(made.after).toBe(0);
  });
});

describe("moveAmong", () => {
  it("stays within the displayed rows, including a partial last row", () => {
    expect(moveAmong(2, "ArrowDown", 18, 6)).toBe(8);
    expect(moveAmong(11, "ArrowDown", 14, 6)).toBe(13);
    expect(moveAmong(13, "ArrowUp", 14, 6)).toBe(7);
    expect(moveAmong(13, "ArrowDown", 14, 6)).toBeNull();
    expect(moveAmong(17, "ArrowRight", 18, 6)).toBeNull();
    expect(moveAmong(0, "End", 12, 4)).toBe(11);
    expect(rowTop(13, layout)).toBe(200);
  });
});

describe("three rows", () => {
  for (const c of [1, 2, 3, 4, 5, 6, 8, 9, 17]) {
    it(`keeps a single prefix across page boundaries with ${c} columns`, () => {
      for (const n of [0, 1, 3*c-1, 3*c, 3*c+1, 23, 24, 25, 106]) {
        const all = Array.from({ length: n }, (_, i) => i);
        const pages = [all.slice(0, 24)];
        for (let i = 24; i < n; i += 24) {
          const interim = resultPrefix(pages, c, false, true);
          expect(interim.needPage).toBe(i <= 3*c);
          expect(interim.loaded).toBe(i);
          pages.push(all.slice(i, i + 24));
        }
        pages.push([]);
        const prefix = resultPrefix(pages, c, false, false);
        expect(prefix.batches.flat()).toEqual(all.slice(0, 3*c));
        expect(prefix.canExpand).toBe(n > 3*c);
        expect(prefix.needPage).toBe(false);
        const open = resultPrefix(pages, c+1, true, true);
        expect(open.batches.flat()).toEqual(all);
        expect(open.canExpand || open.needPage).toBe(false);
      }
    });
  }
});
