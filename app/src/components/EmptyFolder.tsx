import { t } from "../i18n";
import styles from "./EmptyFolder.module.css";

export function EmptyFolder() {
  return (
    <div className={styles.empty}>
      <p className={styles.title}>{t("这里没有可显示的内容。")}</p>
      <p className={styles.hint}>{t("只列出文件夹和支持的文件（图片、视频、音频和文档）。")}</p>
    </div>
  );
}
