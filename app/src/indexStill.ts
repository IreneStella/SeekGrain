import { t } from "./i18n";
import type { Progress } from "./api";


export function isStill({ paused, heldUntil }: Pick<Progress, "paused" | "heldUntil">): boolean {
  return paused || heldUntil !== null;
}

/** What stands in place of the time left: "已暂停", or when indexing goes on again ("01:00 开始索引"). */
export function stillText({ paused, heldUntil }: Pick<Progress, "paused" | "heldUntil">, short = false): string | null {
  if (paused) return t("已暂停");
  if (heldUntil === null) return null;
  return short ? t("{0} 开始", heldUntil) : t("等待索引时段，{0} 开始", heldUntil);
}
