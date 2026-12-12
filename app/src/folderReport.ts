import { t } from "./i18n";
import type { AddedFolders } from "./api";


export interface Said {
  text: string;
  refused: boolean;
}

export function folderName(path: string): string {
  const trimmed = path.replace(/[\\/]+$/, "");
  const name = trimmed.split(/[\\/]/).pop() ?? trimmed;
  return name === "" || name.endsWith(":") ? trimmed + "\\" : name;
}

function names(paths: string[]): string {
  const shown = paths.slice(0, 3).map((path) => `“${folderName(path)}”`).join("、");
  return paths.length > 3 ? t("{0}等 {1} 个文件夹", shown, paths.length) : shown;
}

export function describeAdded(said: AddedFolders): Said[] {
  const lines: Said[] = [];
  if (said.added.length > 0) lines.push({ get text() { return t("已添加{0}，开始索引。", names(said.added)); }, refused: false });
  for (const [inner, into] of said.absorbed) {
    lines.push({ get text() { return t("原有的“{0}”已并入“{1}”，已索引的内容保留。", folderName(inner), folderName(into)); }, refused: false });
  }
  const absorbed = new Set(said.absorbed.map(([inner]) => inner));
  for (const [path, holder] of said.covered) {
    if (absorbed.has(path)) continue;
    lines.push({ get text() { return t("“{0}”已包含在“{1}”中，无需重复添加。", folderName(path), folderName(holder)); }, refused: false });
  }
  if (said.rescanned.length > 0) lines.push({ get text() { return t("{0}已在索引中，将只检查其中的变化。", names(said.rescanned)); }, refused: false });
  for (const [chosen, real] of said.aliased ?? []) {
    lines.push({ get text() { return t("“{0}”是“{1}”的另一个名称（链接、联接点、短名称或映射的驱动器），已按实际位置添加。", folderName(chosen), real); }, refused: false });
  }
  for (const [path, why] of said.refused) lines.push({ get text() { return t("“{0}”未添加。{1}", folderName(path), why); }, refused: true });
  return lines;
}



export function sayingAlso(shown: Said[] | null, line: Said): Said[] | null {
  const lines = shown ?? [];
  return lines.some((each) => each.text === line.text) ? null : [...lines, line];
}

export function needsAttention(lines: Said[]): boolean {
  return lines.some((line) => line.refused);
}


export function pathKey(path: string): string {
  const text = path.replace(/\//g, "\\").replace(/^\\\\\?\\/, "").toLowerCase();
  const trimmed = text.replace(/\\+$/, "");
  return trimmed.endsWith(":") ? `${trimmed}\\` : trimmed;
}


export function ownerOf(path: string, roots: string[]): string | null {
  const key = pathKey(path);
  let best: string | null = null;
  for (const root of roots) {
    const outer = pathKey(root);
    const inside = key.length > outer.length && key.startsWith(outer) && (outer.endsWith("\\") || key[outer.length] === "\\");
    if (inside && (best === null || outer.length > pathKey(best).length)) best = root;
  }
  return best;
}


export function belowOwner(path: string, owner: string): string {
  return path.slice(owner.replace(/[\\/]+$/, "").length).replace(/^[\\/]+/, "");
}
