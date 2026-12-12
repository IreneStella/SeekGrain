import { describe, expect, it } from "vitest";
import type { MatchDetails, SearchHit } from "./api";
import { openingAt } from "./openingAt";

const hit = (over: Partial<SearchHit>): SearchHit => ({
  path: "D:\\t\\a.pdf",
  name: "a.pdf",
  folder: "D:\\t",
  category: "document",
  modified: 0,
  size: 1,
  score: 1,
  reason: "meaning",
  byWords: null,
  at: null,
  copies: [],
  ...over,
});

const onPage = (page: number | null): MatchDetails => ({
  snippets: [{ parts: [{ text: "x", hit: true }], page }],
  closest: null,
  code: null,
});

describe("where a result opens", () => {
  it("opens a PDF at the page its meaning was found on", () => {
    expect(openingAt(hit({ at: 7 }), undefined)).toBe(7);
    expect(openingAt(hit({ at: 1 }), undefined)).toBeNull();
  });
  it("opens a PDF at the page its words were found on", () => {
    expect(openingAt(hit({ reason: "words", at: null }), onPage(12))).toBe(12);
    expect(openingAt(hit({ reason: "words", at: null }), undefined)).toBeNull();
  });
  it("opens other documents as usual", () => {
    expect(openingAt(hit({ name: "a.docx", path: "D:\\t\\a.docx", at: 3 }), onPage(3))).toBeNull();
    expect(openingAt(hit({ name: "a.pptx", path: "D:\\t\\a.pptx", at: 3 }), undefined)).toBeNull();
  });
  it("opens a video at its moment, a sound at the moment heard more closely", () => {
    expect(openingAt(hit({ category: "video", name: "v.mp4", at: 95_000 }), undefined)).toBe(95);
    expect(openingAt(hit({ category: "video", name: "v.mp4", at: 0 }), undefined)).toBeNull();
    expect(openingAt(hit({ category: "audio", name: "s.mp3", at: 40_000 }), undefined)).toBe(40);
    expect(openingAt(hit({ category: "audio", name: "s.mp3", at: 40_000 }), undefined, 42_500)).toBe(42.5);
  });
  it("opens pictures and code as before", () => {
    expect(openingAt(hit({ category: "image", name: "p.jpg", at: 3 }), undefined)).toBeNull();
    expect(openingAt(hit({ category: "code", name: "m.rs", at: 3 }), undefined)).toBeNull();
  });
});
