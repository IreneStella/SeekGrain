import type { LiveText } from "../i18n/liveText";
import { t } from "../i18n";
import { DatabaseZap } from "lucide-react";
import type { Category, Progress } from "../api";
import { NO_TYPES_TIP } from "../indexTypes";
import { SELECTING_FROM } from "../selection";
import { SWITCH_NAME } from "../indexView";
import { Button } from "./Button";
import { IndexHeader } from "./IndexHeader";
import { MorphButton } from "./MorphButton";
import { IndexProgress } from "./IndexProgress";
import { TypeToggles } from "./TypeToggles";
import styles from "./TopBar.module.css";

interface SelectionActions {
  selected: number;
  add: number;
  onAdd: () => void;
}

interface Props {
  onBack: () => void;
  progress: Progress | null;
  secondsLeft: number | null;
  onRefreshProgress: () => Promise<void>;
  onIndexAll: () => void;
  onError: (message: LiveText) => void;
  stoppedAt: number;
  selection: SelectionActions;
  active: boolean;
  onSimpleView: () => void;
  types: Category[] | null;
  onToggleType: (type: Category) => void;
}

function plural(count: number): string {
  return count === 1 ? "item" : "items";
}

export function TopBar({
  onBack,
  progress,
  secondsLeft,
  onRefreshProgress,
  onIndexAll,
  onError,
  stoppedAt,
  selection,
  active,
  onSimpleView,
  types,
  onToggleType,
}: Props) {
  const selecting = selection.selected >= SELECTING_FROM;
  const noTypes = types?.length === 0;
  return (
    <header className={styles.bar} data-busy={progress ? "" : undefined}>
      <IndexHeader onBack={onBack} />
      <div className={styles.middle}>
        <IndexProgress
          progress={progress}
          secondsLeft={secondsLeft}
          onRefresh={onRefreshProgress}
          onError={onError}
          stoppedAt={stoppedAt}
          active={active}
        />
        <TypeToggles types={types} onToggle={onToggleType} />
      </div>
      <div className={styles.actions}>
        <Button
          variant="secondary"
          className={styles.simpleButton}
          onClick={onSimpleView}
          style={{ viewTransitionName: active ? SWITCH_NAME : undefined }}
        >{t("简洁视图")}</Button>
        <MorphButton
          variant="primary"
          className={styles.indexButton}
          selecting={selecting}
          icon={<DatabaseZap size={15} />}
          iconSize={15}
          label={t("索引所选")}
          selectingLabel={t("索引所选")}
          onClick={selection.onAdd}
          disabled={noTypes || !selecting || selection.add === 0}
          data-tooltip={
            noTypes
              ? NO_TYPES_TIP()
              : !selecting
                ? t("先选择要索引的文件夹或文件")
                : selection.add === 0
                  ? t("所选内容中没有可索引的项目")
                  : t("索引所选的 {0} 项", selection.add)
          }
        />
      </div>
    </header>
  );
}
