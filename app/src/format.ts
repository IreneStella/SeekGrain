import { byLocale, locale, t } from "./i18n";
import type { Category, Entry } from "./api";

const UNITS = ["B", "KB", "MB", "GB", "TB"];
const decimals = byLocale(() => new Intl.NumberFormat(locale(), { maximumFractionDigits: 1 }));
const whole = byLocale(() => new Intl.NumberFormat(locale(), { maximumFractionDigits: 0 }));
const when = byLocale(() => new Intl.DateTimeFormat(locale(), { dateStyle: "medium", timeStyle: "short" }));

export function formatSize(bytes: number, precise = false): string {
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < UNITS.length - 1) {
    value /= 1024;
    unit++;
  }
  return `${((value < 10 || precise) && unit > 0 ? decimals() : whole()).format(value)} ${UNITS[unit]}`;
}

export function formatFiles(files: number): string {
  return t("{0} 个文件", files.toLocaleString(locale()));
}

export function formatModified(milliseconds: number): string {
  return when().format(new Date(milliseconds));
}

const month = byLocale(() => new Intl.DateTimeFormat(locale(), { month: "short", year: "numeric" }));

export function formatMonth(milliseconds: number): string {
  return month().format(new Date(milliseconds));
}

export const CATEGORY_LABELS = byLocale<Record<Category, string>>(() => ({ image: t("图片"), video: t("视频"), audio: t("音频"), document: t("文档"), code: t("代码") }));

export function typeLabel(entry: Entry): string {
  if (entry.kind === "drive") return t("驱动器");
  if (entry.kind === "folder") return t("文件夹");
  return entry.category ? CATEGORY_LABELS()[entry.category] : t("文件");
}

const counts = byLocale(() => new Intl.NumberFormat(locale()));

export function describeIndexTotals(files: number, bytes: number): string {
  return t("已索引 {0} 个文件（{1}）", counts().format(files), files === 0 ? "0 MB" : formatSize(bytes, true));
}

const UNITS_OF = byLocale<Record<string, string>>(() => ({ item: t("项"), folder: t("个文件夹"), file: t("个文件") }));

function plural(count: number, one: string): string {
  if (locale() === "en") return `${count.toLocaleString("en")} ${one}${count === 1 ? "" : "s"}`;
  return `${count.toLocaleString(locale())} ${UNITS_OF()[one] ?? one}`;
}

export function splitItems(entries: Entry[]): { total: string; detail: string | null } {
  const files = entries.filter((entry) => entry.kind === "file").length;
  const folders = entries.length - files;
  return {
    total: plural(entries.length, "item"),
    detail: files > 0 && folders > 0 && locale() === "en" ? `(${plural(folders, "folder")}, ${plural(files, "file")})` : files > 0 && folders > 0 ? `（${plural(folders, "folder")}，${plural(files, "file")}）` : null,
  };
}

export function describeItems(entries: Entry[]): string {
  const { total, detail } = splitItems(entries);
  return detail ? `${total} ${detail}` : total;
}

const downloadedFormat = byLocale(() => new Intl.NumberFormat(locale(), { minimumFractionDigits: 1, maximumFractionDigits: 1 }));
export function nameParts(name: string): string[] {
  return name.split(/(?<=[_\-.])|(?<=[a-z0-9])(?=[A-Z])/);
}

const totalFormat = byLocale(() => new Intl.NumberFormat(locale(), { maximumFractionDigits: 0 }));

export function describeDownload(done: number, total: number): string {
  const percent = total > 0 ? Math.min(100, Math.floor((done / total) * 100)) : 0;
  return `${downloadedFormat().format(done / 1e6)} / ${totalFormat().format(total / 1e6)} MB（${percent}%）`;
}
