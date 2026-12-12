import { describe, expect, it } from "vitest";
import { understand } from "./understand";

const now = new Date(2026, 11, 11, 12);
describe("Japanese file nouns and file dates", () => {
  it.each([
    ["夜の街並みの写真", "image", "夜の街並み"],
    ["猫の画像を探してください", "image", "猫"],
    ["海の動画", "video", "海"],
    ["鳥の音声", "audio", "鳥"],
    ["会議の録音ファイル", "audio", "会議"],
    ["契約の文書", "document", "契約"],
    ["契約のPDF", "document", "契約"],
    ["検索のソースコード", "code", "検索"],
    ["エラーのスクリーンショット", "image", "エラー スクリーンショット"],
  ])("%s", (q, type, text) => {
    const u = understand(q, now);
    expect([u.fileType, u.text, u.from, u.to]).toEqual([type, text, null, null]);
  });
  it.each([
    ["先月の写真", "2026年11月", "2026年11月", ""],
    ["今月の動画", "2026年12月", "2026年12月", ""],
    ["先々月の文書", "2026年10月", "2026年10月", ""],
    ["去年の写真", "2025年1月", "2025年12月", ""],
    ["2024年3月の写真", "2024年3月", "2024年3月", ""],
    ["先月に作成した文書", "2026年11月", "2026年11月", ""],
    ["先月に撮影した海の写真", "2026年11月", "2026年11月", "海"],
    ["2025年に作成した契約の文書", "2025年1月", "2025年12月", "契約"],
  ])("%s", (q, from, to, text) => {
    const u = understand(q, now);
    expect([u.from?.label, u.to?.label, u.text]).toEqual([from, to, text]);
  });
  it.each([
    "写真編集ソフト", "動画の作り方", "音声認識の仕組み", "写真と動画", "写真ではない",
    "写真一覧.txt", "C:\\test\\先月の写真.jpg", "「先月の写真」", "写真という文字を含む文書",
    "2024年13月の写真", "2024年3月15日の写真", "昨日の写真", "先週の写真",
  ])("does not invent a date or type from %s", q => {
    const u = understand(q, now);
    expect([u.from, u.to]).toEqual([null, null]);
    if (!q.endsWith("の写真")) expect(u.fileType).toBeNull();
    expect(u.text).not.toBe("");
  });
  it("preserves content dates and supports ignoring a suggestion", () => {
    const u = understand("2024年の売上の文書", now);
    expect(u.from).toBeNull();
    expect(u.text).toBe("2024年の売上");
    expect(u.aboutDates?.words).toEqual(["2024年"]);
    expect(understand("先月の写真", now, ["写真"]).fileType).toBeNull();
    expect(understand("先月の写真", now, ["先月"]).from).toBeNull();
    expect(understand("エラーのスクリーンショット", now, ["スクリーンショット"]).text).toBe("エラーのスクリーンショット");
    expect(understand("2024年の売上の文書", now, [], ["2024年"]).from?.label).toBe("2024年1月");
  });
  it("handles the year boundary and leaves Chinese/English filters usable in mixed text", () => {
    expect(understand("先月の写真", new Date(2026, 0, 1)).from?.label).toBe("2025年12月");
    expect(understand("上个月的日本照片", now).fileType).toBe("image");
    expect(understand("photos of 京都", now).fileType).toBe("image");
  });
});
