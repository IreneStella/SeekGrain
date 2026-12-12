import { byLocale, t } from "../i18n";
import { ArrowUpRight } from "lucide-react";
import { api } from "../api";
import styles from "./LegalCorner.module.css";

// SeekGrain: the link goes to the upstream Mesa project, so it says so; SeekGrain has no project page of its own.
const LICENSE = byLocale(() => t("许可证"));

export function LegalCorner({ onOpenLicenses }: { onOpenLicenses: () => void }) {
  return (
    <span className={styles.legal}>
      <button type="button" className={styles.license} onClick={onOpenLicenses}>
        {LICENSE()}
      </button>
      <span className={styles.divider} aria-hidden />
      <button
        type="button"
        className={styles.project}
        onClick={() => api.openProjectPage().catch(() => {})}
      >{t("上游 Mesa")}<ArrowUpRight size={12} aria-hidden />
      </button>
    </span>
  );
}
