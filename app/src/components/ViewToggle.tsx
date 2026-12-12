import { t } from "../i18n";
import { ChartNoAxesColumn, LayoutGrid } from "lucide-react";
import { cx } from "../cx";
import type { ViewMode } from "../useViewMode";
import styles from "./ViewToggle.module.css";

const ROWS = [6, 12, 18];
const STROKE = 2.25;

function ListRows({ size }: { size: number }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={STROKE}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      {ROWS.map((y) => (
        <g key={y}>
          <rect x="3" y={y - 1.75} width="3.5" height="3.5" rx="1" fill="currentColor" stroke="none" />
          <path d={`M10 ${y}H21`} />
        </g>
      ))}
    </svg>
  );
}

interface Props {
  view: ViewMode;
  onChange: (view: ViewMode) => void;
}

export function ViewToggle({ view, onChange }: Props) {
  return (
    <div className={styles.group} role="group" aria-label={t("视图")} data-slide="item">
      <button
        type="button"
        className={cx(styles.button, view === "grid" && styles.selected)}
        aria-pressed={view === "grid"}
        aria-label={t("网格视图")}
        data-tooltip={t("网格视图")}
        onClick={() => onChange("grid")}
      >
        <LayoutGrid size={16} strokeWidth={STROKE} aria-hidden />
      </button>
      <button
        type="button"
        className={cx(styles.button, view === "list" && styles.selected)}
        aria-pressed={view === "list"}
        aria-label={t("列表视图")}
        data-tooltip={t("列表视图")}
        onClick={() => onChange("list")}
      >
        <ListRows size={16} />
      </button>
    </div>
  );
}

interface FillToggleProps {
  on: boolean;
  onChange: (on: boolean) => void;
  entering: boolean;
  leaving: boolean;
  onLeft: () => void;
}

export function FillToggle({ on, onChange, entering, leaving, onLeft }: FillToggleProps) {
  const label = on ? t("隐藏各文件夹中可索引文件的占比") : t("显示各文件夹中可索引文件的占比");
  return (
    <div
      className={cx(styles.group, entering && styles.entering, leaving && styles.leaving)}
      data-slide="item"
      inert={leaving}
      onAnimationEnd={(e) => leaving && e.target === e.currentTarget && onLeft()}
    >
      <button
        type="button"
        className={cx(styles.button, on && styles.selected)}
        aria-pressed={on}
        aria-label={t("各文件夹中可索引文件的占比")}
        data-tooltip={label}
        onClick={() => onChange(!on)}
      >
        <ChartNoAxesColumn size={16} strokeWidth={STROKE} aria-hidden />
      </button>
    </div>
  );
}
