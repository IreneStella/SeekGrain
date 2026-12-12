import { useSyncExternalStore } from "react";
import en from "./en.json";
import ja from "./ja.json";
import hk from "./zh-HK.json";
import tw from "./zh-TW.json";

export type Locale = "zh-CN" | "zh-HK" | "zh-TW" | "en" | "ja";
export type Language = Locale | "system";
type Message = keyof typeof en;
const translations: Record<Exclude<Locale, "zh-CN">, Record<Message, string>> = { en, ja, "zh-HK": hk, "zh-TW": tw };
let active: Locale = "zh-CN";
let preference: Language = "system";
const listeners = new Set<() => void>();

export const locale = () => active;
export const languagePreference = () => preference;
export function setLanguageState([choice, resolved]: [Language, Locale]) {
  const changed = active !== resolved || preference !== choice;
  active = resolved;
  preference = choice;
  if (typeof document !== "undefined") document.documentElement.lang = resolved;
  if (changed) for (const listener of listeners) listener();
}

const subscribe = (listener: () => void) => {
  listeners.add(listener);
  return () => { listeners.delete(listener); };
};
export function useLanguage() {
  return useSyncExternalStore(subscribe, () => preference + "/" + active);
}

// Keep precomputed labels and Intl formatters stable within a locale, including in memoized components.
export function byLocale<T>(make: () => T): () => T {
  const cache = new Map<Locale, T>();
  return () => {
    if (!cache.has(active)) cache.set(active, make());
    return cache.get(active)!;
  };
}

const singular: Partial<Record<Message, string>> = {
  "{0} 张图片": "{0} image",
  "{0} 个视频": "{0} video",
  "{0} 个音频文件": "{0} audio file",
  "{0} 个文档": "{0} document",
  "{0} 个代码文件": "{0} code file",
  "还有 {0} 行（打开文件查看）": "{0} more line (open the file to view)",
  "{0} 个文件": "{0} file",
  "已索引 {0} 个文件（{1}）": "{0} file indexed ({1})",
  "{0} 项": "{0} item",
  "排除了 {0} 个文件夹": "{0} folder excluded",
  "将移除这个文件夹中已索引的 {0} 个文件。": "This will remove {0} indexed file from this folder’s index.",
  "{0} 个文件无法读取或无法生成向量，不会出现在语义搜索结果中。": "Couldn’t read or generate a vector for {0} file. It won’t appear in semantic search.",
  "以 {0} 个文件为样例搜索{1}。按下可更改。": "Search using {0} file{1}. Click to change.",
};

export function t(key: Message, ...values: (string | number)[]): string {
  let message = active === "zh-CN" ? key : translations[active][key];
  if (active === "en" && String(values[0]) === "1") message = singular[key] ?? message;
  return message.replace(/\{(\d+)\}/g, (_, index: string) => String(values[Number(index)]));
}

