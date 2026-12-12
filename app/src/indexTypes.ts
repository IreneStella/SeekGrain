import { byLocale, t } from "./i18n";
import type { Category } from "./api";

export const TYPE_ORDER: Category[] = ["document", "image", "video", "audio", "code"];
export const DEFAULT_TYPES: Category[] = ["document", "image"];

export const TYPE_NAMES = byLocale<Record<Category, string>>(() => ({
  image: t("图片"),
  document: t("文档"),
  video: t("视频"),
  audio: t("音频"),
  code: t("代码"),
}));

export function typeOffTip(type: Category): string {
  if (type === "code") return t("代码未纳入索引，可在上方栏中开启。");
  return t("{0}未纳入索引，可在上方栏中开启。", TYPE_NAMES()[type]);
}

export const NO_TYPES_TIP = byLocale(() => t("尚未选择要索引的文件类型。"));

const TYPE_WORDS = byLocale<Record<Category, string>>(() => ({
  image: t("图片"),
  document: t("文档"),
  video: t("视频"),
  audio: t("音频"),
  code: t("代码"),
}));

export function typesToIndex(indexed: Category[], picked: Category[], nothingIndexed: boolean): Category[] {
  const chosen = nothingIndexed ? new Set(picked) : new Set([...indexed, ...picked]);
  return TYPE_ORDER.filter((type) => chosen.has(type));
}

export function hasNewTypes(indexed: Category[], picked: Category[]): boolean {
  return picked.some((type) => !indexed.includes(type));
}

export function describeTypes(types: Category[]): string {
  const words = TYPE_ORDER.filter((type) => types.includes(type)).map((type) => TYPE_WORDS()[type]);
  if (words.length <= 1) return words.join("");
  return t("{0}和{1}", words.slice(0, -1).join("、"), words[words.length - 1]);
}
