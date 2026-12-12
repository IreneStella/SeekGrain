import { describe, expect, it } from "vitest";
import { matchReason } from "./matchReason";

describe("few files", () => {
  const video = { reason: "fewFiles" as const, byWords: null, at: 61_000, category: "video" as const, name: "clip_01.mp4" };
  it("says the files are listed for reference in a small index, and keeps the best moment", () => {
    expect(matchReason({ hit: video, query: "高速公路", withFiles: false, weak: false, filtered: false })).toEqual({
      kind: "filters",
      text: "已索引的文件不多，一并列出（仅供参考）",
      detail: "最相关处：1:01",
      faint: true,
    });
  });
  it("says a file after the close ones only meets the filter", () => {
    expect(matchReason({ hit: video, query: "烟花", withFiles: false, weak: true, filtered: true }).text).toBe("符合筛选条件，但与查询内容关系不明显（仅供参考）");
    expect(matchReason({ hit: video, query: "烟花", withFiles: false, weak: true, filtered: false }).text).toBe("与查询内容关系不明显（仅供参考）");
  });
  it("points at the page of a paged document", () => {
    const pdf = { ...video, category: "document" as const, name: "long_report_200p.pdf", at: 173 };
    expect(matchReason({ hit: pdf, query: "柴油", withFiles: false, weak: false, filtered: false }).detail).toBe("最相关处：第 173 页");
  });
});

describe("a recording that only sounds alike", () => {
  it("is listed for reference, not as highly related", () => {
    const said = matchReason({ hit: { reason: "soundLike" as const, byWords: null, at: 2_000, category: "audio" as const, name: "sound_07.flac" }, query: "婴儿哭声", withFiles: false, weak: false });
    expect(said.text).toBe("声音与描述相近（相似的声音难以区分，仅供参考）");
    expect(said.faint).toBe(true);
  });
});

