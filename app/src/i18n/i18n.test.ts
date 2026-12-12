import { afterEach, describe, expect, it } from "vitest";
import { formatFiles, formatModified, formatSize } from "../format";
import { understand } from "../understand";
import { matchReason } from "../matchReason";
import { setLanguageState, t, type Locale } from "./index";
import en from "./en.json";
import ja from "./ja.json";
import hk from "./zh-HK.json";
import tw from "./zh-TW.json";

const locales: Locale[] = ["zh-CN", "zh-HK", "zh-TW", "en", "ja"];
afterEach(() => setLanguageState(["system", "zh-CN"]));

describe("display language", () => {
  it("keeps both translations and their arguments in sync with each source message", () => {
    for (const catalog of [ja, hk, tw]) expect(Object.keys(catalog).sort()).toEqual(Object.keys(en).sort());
    const slots = (s: string) => [...s.matchAll(/\{\d+\}/g)].map(m => m[0]).sort();
    for (const key of Object.keys(en) as (keyof typeof en)[]) {
      for (const catalog of [en, ja, hk, tw]) expect(slots(catalog[key]), key).toEqual(slots(key));
    }
  });

  it("keeps literal query text intact even when it looks like a UI message or an interpolation token", () => {
    const name = "索引 {0} $& 海岸";
    for (const lang of locales) {
      setLanguageState([lang, lang]);
      expect(t("包含 {0}", name)).toContain(name);
      expect(matchReason({ hit: { name, reason: "words", byWords: "name", category: "document", at: null },
        query: name, weak: false, withFiles: false }).text).toContain(name);
    }
  });

  it("parses filenames, semantic text and filters independently of the display language", () => {
    const now = new Date(2026, 11, 1);
    for (const q of ["Harbor-37", "青色の警告灯", "photos of a city skyline at night", "夜の街並みの写真", "写真 coffee 咖啡", "上个月的照片", "上個月的維港相片", "上個月的台北照片", 'photos of "東京タワー" in 2024']) {
      const baseline = understand(q, now);
      for (const lang of locales) {
        setLanguageState([lang, lang]);
        expect(understand(q, now)).toEqual(baseline);
      }
    }
  });

  it("uses regional software terminology without translating literal arguments", () => {
    for (const [lang, shortcut, software] of [["zh-HK", "快捷鍵", "JavaScript 套件"], ["zh-TW", "快速鍵", "JavaScript 套件"]] as const) {
      setLanguageState([lang, lang]);
      expect(t("快捷键")).toBe(shortcut);
      expect(t("JavaScript 软件包")).toBe(software);
      expect(t("文件夹")).toBe("資料夾");
      expect(t("音频")).toBe("音訊");
      expect(t("包含 {0}", "D:\\原始文件\\照片-{0}-$&.jpg")).toContain("D:\\原始文件\\照片-{0}-$&.jpg");
    }
  });

  it("uses the selected locale for dates and handles singular, zero and plural counts", () => {
    const time = new Date(2026, 11, 1, 13, 15).getTime();
    for (const lang of locales) {
      setLanguageState([lang, lang]);
      expect(formatModified(time)).toBe(new Intl.DateTimeFormat(lang,{dateStyle:"medium",timeStyle:"short"}).format(time));
      expect(formatSize(1536)).toBe("1.5 KB");
    }
    setLanguageState(["en","en"]);
    expect([0,1,2].map(formatFiles)).toEqual(["0 files","1 file","2 files"]);
  });
});

