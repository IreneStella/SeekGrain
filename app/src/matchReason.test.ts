import { describe, expect, it } from "vitest";
import { matchReason } from "./matchReason";

describe("search evidence", () => {
  const video = { reason: "meaning" as const, byWords: null, at: 61_000, category: "video" as const, name: "clip_01.mp4" };
  it("describes the evidence without assigning a grade", () => {
    expect(matchReason({ hit: video, query: "高速公路", withFiles: false })).toEqual({
      kind: "meaning",
      text: "按内容相似度匹配",
      detail: "最相关处：1:01",
    });
    expect(matchReason({ hit: { ...video, reason: null }, query: "", withFiles: false }).kind).toBe("filters");
    expect(matchReason({ hit: video, query: "", withFiles: true }).kind).toBe("meaning");
  });
  it("points at the page of a paged document", () => {
    const pdf = { ...video, category: "document" as const, name: "long_report_200p.pdf", at: 173 };
    expect(matchReason({ hit: pdf, query: "柴油", withFiles: false }).detail).toBe("最相关处：第 173 页");
  });
});

describe("a recording that only sounds alike", () => {
  it("explains that similar sounds can be hard to distinguish", () => {
    const said = matchReason({ hit: { reason: "soundLike" as const, byWords: null, at: 2_000, category: "audio" as const, name: "sound_07.flac" }, query: "婴儿哭声", withFiles: false });
    expect(said.text).toBe("按声音相似度匹配，相似的声音可能难以区分");
    expect(said.faint).toBe(true);
  });
});

