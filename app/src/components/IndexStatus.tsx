import { t } from "../i18n";
import { useEffect, useRef, useState } from "react";
import { ChevronRight } from "lucide-react";
import { api, type Overview, type Progress, type StorageProblem } from "../api";
import { cx } from "../cx";
import { formatSize } from "../format";
import { stillText } from "../indexStill";
import { prefersReducedMotion } from "../motion";
import { Bar, figures, Label } from "./IndexProgress";
import { Reveal } from "./Reveal";
import styles from "./IndexStatus.module.css";

interface Props {
  overview: Overview | null;
  onOpenIndex: () => void;
  attention: number;
  raised?: boolean;
  keepsFocus?: boolean;
}

const SWELL_PX = 3;

function PillCount({ paused, count }: { paused: string | null; count: string }) {
  const [arrivedWith] = useState(count !== "");
  const [kept, setKept] = useState(count);
  if (count && count !== kept) setKept(count);
  if (!paused && !count && !kept) return null;
  const separator = paused ? " · " : "";
  return (
    <span className={styles.count}>
      {paused}
      {arrivedWith ? (
        count && `${separator}${count}`
      ) : (
        <Reveal show={count !== ""}>
          <span className={styles.figures}>
            {separator}
            {kept}
          </span>
        </Reveal>
      )}
    </span>
  );
}


function StorageNotice({ storage }: { storage: StorageProblem }) {
  const [retrying, setRetrying] = useState(false);
  const [stillShort, setStillShort] = useState(false);
  const retry = () => {
    setRetrying(true);
    api.retryStorage().then(
      () => {
        setRetrying(false);
        setStillShort(false);
      },
      () => {
        setRetrying(false);
        setStillShort(true);
      },
    );
  };
  return (
    <p key="storage" className={cx(styles.empty, styles.storage)} role="alert">
      <span>{t("存储空间不足，部分文件尚未存入索引（可用")}{formatSize(storage.freeBytes)}{t("，至少需要")}{formatSize(storage.needBytes)}）。
        {stillShort ? t("空间仍然不足，请先释放空间。") : storage.autoLeft > 0 ? t("释放空间后会自动继续。") : ""}
      </span>
      <button type="button" className={styles.link} onClick={retry} disabled={retrying}>
        {retrying ? t("正在重试…") : t("重试")}
        <ChevronRight size={14} aria-hidden />
      </button>
    </p>
  );
}

export function IndexStatus({ overview, onOpenIndex, attention, raised = false, keepsFocus = raised }: Props) {
  const empty = useRef<HTMLParagraphElement>(null);
  const attended = useRef(attention);
  useEffect(() => {
    if (attention === attended.current) return;
    attended.current = attention;
    const still = prefersReducedMotion();
    const none = { backgroundColor: "transparent", boxShadow: "0 0 0 0 transparent" };
    const lit = {
      backgroundColor: "var(--color-selected-bg)",
      boxShadow: `0 0 0 ${still ? 0 : SWELL_PX}px var(--color-selected-bg)`,
      offset: 0.25,
    };
    empty.current?.animate([none, lit, none], { duration: 500, easing: "ease-out" });
  }, [attention]);

  const now = overview?.progress ?? null;
  const [kept, setKept] = useState<Progress | null>(now);
  if (now && now !== kept) setKept(now);
  const leaving = !now && kept !== null;
  const progress = now ?? kept;

  let content = null;
  if (overview?.storage && !now) {
    content = <StorageNotice storage={overview.storage} />;
  } else if (progress) {
    const count = figures(progress);
    content = (
      <button key="progress" type="button" className={cx(styles.progress, raised && styles.raised, leaving && styles.leaving)}
        onMouseDown={keepsFocus ? (e) => e.preventDefault() : undefined}
        onAnimationEnd={leaving ? (e) => { if (e.target === e.currentTarget) setKept(null); } : undefined}
        disabled={leaving || undefined}
        onClick={onOpenIndex} data-tooltip={leaving ? undefined : t("查看索引")} data-pill>
        <Label progress={progress} />
        <Bar progress={progress} />
        <PillCount paused={stillText(progress, true)} count={count} />
        <ChevronRight size={16} className={styles.chevron} aria-hidden />
      </button>
    );
  } else if (overview?.empty) {
    content = (
      <p key="empty" ref={empty} className={styles.empty}>{t("还没有索引任何内容。")}<button type="button" className={styles.link} onClick={onOpenIndex}>{t("选择要索引的内容")}<ChevronRight size={14} aria-hidden />
        </button>
      </p>
    );
  }
  return (
    <div className={styles.slot} aria-live="polite">
      {content}
    </div>
  );
}
