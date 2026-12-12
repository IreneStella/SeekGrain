import { t } from "./i18n";
import type { SearchHit } from "./api";
import type { MenuItem } from "./components/ContextMenu";
import { fileManager } from "./platform";

export interface ResultActions {
  
  open: (hit: SearchHit, heard?: number | null) => void;
  openAt: (hit: SearchHit, line: number) => void;
  showInFolder: (hit: SearchHit) => void;
  copyFiles: (hits: SearchHit[]) => Promise<void>;
  copyPaths: (hits: SearchHit[]) => Promise<void>;
}

export function resultMenuGroups(hits: SearchHit[], actions: ResultActions): MenuItem[][] {
  const several = hits.length > 1;
  const [only] = hits;
  return [
    ...(several
      ? []
      : [
          [
            { label: t("打开"), onSelect: () => actions.open(only) },
            { label: t("在{0}中显示", fileManager()), onSelect: () => actions.showInFolder(only) },
          ],
        ]),
    [
      { label: t("复制文件"), onSelect: () => void actions.copyFiles(hits).catch(() => {}) },
      { label: t("复制路径"), onSelect: () => void actions.copyPaths(hits).catch(() => {}) },
    ],
  ];
}
