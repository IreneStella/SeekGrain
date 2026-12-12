import { t } from "./i18n";
import type { SearchHit } from "./api";
import { atIsPage, pagingOf } from "./paging";

export interface MatchReason {
  kind: "words" | "meaning" | "filters";
  text: string;
  detail?: string;
  faint?: boolean;
}

export interface Found {
  hit: Pick<SearchHit, "reason" | "byWords" | "at" | "category" | "name">;
  query: string;
  withFiles: boolean;
  files?: string[];
  weak: boolean;
  
  filtered?: boolean;
}

export function formatMoment(milliseconds: number): string {
  const seconds = Math.floor(milliseconds / 1000);
  const [h, m, s] = [Math.floor(seconds / 3600), Math.floor(seconds / 60) % 60, seconds % 60];
  const two = (n: number) => String(n).padStart(2, "0");
  return h > 0 ? `${h}:${two(m)}:${two(s)}` : `${m}:${two(s)}`;
}

export function quotedWords(query: string, how: SearchHit["byWords"]): string {
  const words = query.trim().split(/\s+/).filter(Boolean);
  if (how === "phrase" || words.length <= 1) return `“${query.trim()}”`;
  return words.map((word) => `“${word}”`).join("、");
}

function nameHasAsTyped(name: string, query: string): boolean {
  const fold = (text: string) => text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
  return fold(name).includes(fold(query.trim()));
}

export function matchReason({ hit, query, withFiles, weak, files = [], filtered = true }: Found): MatchReason {
  const paging = pagingOf(hit.name);
  const where =
    hit.at === null
      ? undefined
      : paging && atIsPage(hit.name)
        ? t("最相关处：第 {0} {1}", hit.at, paging === "slide" ? t("张幻灯片") : t("页"))
        : (hit.category === "video" || hit.category === "audio") && hit.at > 0
          ? t("最相关处：{0}", formatMoment(hit.at))
          : undefined;
  switch (hit.reason) {
    case "words":
      if (hit.byWords === "name") return { kind: "words", text: t("文件名包含 {0}", quotedWords(query, nameHasAsTyped(hit.name, query) ? "phrase" : "words")) };
      return { kind: "words", text: t("包含 {0}", quotedWords(query, hit.byWords)) };
    case "meaning":
      return { kind: "meaning", text: t("与查询内容高度相关"), detail: where };
    case "fewFiles":
      if (weak) return { kind: "filters", text: filtered ? t("符合筛选条件，但与查询内容关系不明显（仅供参考）") : t("与查询内容关系不明显（仅供参考）"), detail: where, faint: true };
      return { kind: "filters", text: t("已索引的文件不多，一并列出（仅供参考）"), detail: where, faint: true };
    case "soundLike":
      return { kind: "meaning", text: t("声音与描述相近（相似的声音难以区分，仅供参考）"), detail: where, faint: true };
    case "clues":
      if (files.length > 0) return { kind: "words", text: t("包含样例文件中的文字") };
      return { kind: "words", text: t("文件名出现在搜索内容中") };
  }
  if (weak) return { kind: "meaning", text: t("与查询内容大致相关"), detail: where, faint: true };
  if (!query && !withFiles) return { kind: "filters", text: t("符合所选筛选条件") };
  return { kind: "meaning", text: t("与查询内容高度相关"), detail: where };
}
