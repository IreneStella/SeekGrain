import { afterEach, expect, it } from "vitest";
import { setLanguageState, t, type Locale } from "./index";
import { resolveText } from "./liveText";
import { describeAdded, sayingAlso } from "../folderReport";

afterEach(() => setLanguageState(["system", "zh-CN"]));
it("updates already-created errors, success notices and folder reports without changing literal data", () => {
  const raw = "OS error 5 / 写真 {0}.txt";
  const error = () => t("无法打开 {0}。{1}", "写真 {0}.txt", raw);
  const success = () => t("已清除全部索引数据。");
  const added = describeAdded({added:["D:\\test\\写真"], covered:[], absorbed:[], rescanned:[], refused:[], aliased:[]});
  const texts = [];
  for (const lang of ["zh-CN", "en", "ja"] as Locale[]) {
    setLanguageState([lang, lang]);
    expect(resolveText(error)).toContain(raw);
    expect(resolveText(raw)).toBe(raw);
    expect(resolveText(null)).toBeNull();
    expect(added[0].text).toContain("写真");
    expect(sayingAlso(added, added[0])).toBeNull();
    texts.push([resolveText(error), resolveText(success), added[0].text]);
  }
  for (let i=0;i<3;i++) expect(new Set(texts.map(row=>row[i])).size).toBe(3);
});
