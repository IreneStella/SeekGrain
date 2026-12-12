import { t } from "./i18n";
import type { Entry } from "./api";
import type { MenuItem } from "./components/ContextMenu";
import { counted } from "./menuTargets";
import type { IndexActions } from "./useIndexActions";
import { fileManager } from "./platform";

export function menuGroups(
  targets: Entry[],
  actions: IndexActions,
  open: (entry: Entry) => void,
  showInFolder: (entry: Entry) => void,
): MenuItem[][] {
  const several = targets.length > 1;
  const [only] = targets;
  return [
    ...(several
      ? []
      : [
          [
            { label: t("打开"), onSelect: () => open(only) },
            ...(only.kind === "drive" ? [] : [{ label: t("在{0}中显示", fileManager()), onSelect: () => showInFolder(only) }]),
          ],
        ]),
    [
      {
        label: counted(t("加入索引"), actions.add, several),
        disabled: actions.add === 0,
        onSelect: actions.doAdd,
      },
    ],
    [
      actions.exclude === 0 && actions.stop > 0
        ? { label: t("取消排除"), onSelect: actions.doStopExcluding }
        : { label: actions.excludeLabel, disabled: actions.exclude === 0, onSelect: actions.doExclude },
      ...(actions.remove > 0
        ? [{ label: counted(t("从索引中移除"), actions.remove, several), danger: true, onSelect: actions.doRemove }]
        : []),
    ],
  ];
}
