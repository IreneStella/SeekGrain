import { t } from "../i18n";
import { ChevronLeft } from "lucide-react";
import { IconButton } from "./IconButton";
import styles from "./IndexHeader.module.css";

export function IndexHeader({ onBack }: { onBack: () => void }) {
  return (
    <div className={styles.heading}>
      <IconButton label={t("返回搜索")} onClick={onBack}>
        <ChevronLeft size={24} absoluteStrokeWidth strokeWidth={1.67} aria-hidden />
      </IconButton>
      <h1 className={styles.title}>{t("索引")}</h1>
    </div>
  );
}
