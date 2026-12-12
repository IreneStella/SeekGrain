import { byLocale, t } from "../i18n";
import { useLayoutEffect, useRef, type ComponentType, type ReactNode } from "react";
import { CircleAlert, CircleCheck, CirclePause, Clock, LoaderCircle, type LucideProps } from "lucide-react";
import type { Entry, IndexStatus } from "../api";
import { cx } from "../cx";
import { NO_TYPES_TIP, typeOffTip } from "../indexTypes";
import styles from "./StatusBadge.module.css";

interface Badge {
  label: string;
  columnText?: string;
  Icon: ComponentType<LucideProps>;
  size: number;
  strokeWidth?: number;
  className: string;
}

function Disc({ size, ring, children }: { size: LucideProps["size"]; ring?: boolean; children: ReactNode }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" aria-hidden="true">
      <circle cx="12" cy="12" r="11" fill="var(--color-badge-disc)" />
      {ring && <circle cx="12" cy="12" r="10.5" fill="none" stroke="var(--color-badge-ring)" strokeWidth="1" />}
      {children}
    </svg>
  );
}

function PartlyIcon({ size = 20 }: LucideProps) {
  return (
    <Disc size={size}>
      <circle cx="12" cy="12" r="7.9" fill="none" stroke="currentColor" strokeWidth="2.2" />
      <path d="M12 12V4.1a7.9 7.9 0 1 1-7.9 7.9z" fill="currentColor" />
    </Disc>
  );
}

interface GlyphProps {
  size: LucideProps["size"];
  scale?: number;
  children: ReactNode;
}

function GlyphDisc({ size, scale = 0.5, children }: GlyphProps) {
  return (
    <Disc size={size} ring>
      <g
        transform={`translate(12 12) scale(${scale}) translate(-12 -12)`}
        fill="none"
        stroke="currentColor"
        strokeWidth={1.75 / scale}
        strokeLinecap="round"
        strokeLinejoin="round"
      >
        {children}
      </g>
    </Disc>
  );
}

function LockDiscIcon({ size = 20 }: LucideProps) {
  return (
    <GlyphDisc size={size}>
      <rect width="18" height="11" x="3" y="11" rx="2" ry="2" />
      <path d="M7 11V7a5 5 0 0 1 10 0v4" />
    </GlyphDisc>
  );
}

function CloudDiscIcon({ size = 20 }: LucideProps) {
  return (
    <GlyphDisc size={size} scale={0.6}>
      <path d="M17.5 19H9a7 7 0 1 1 6.71-9h1.79a4.5 4.5 0 1 1 0 9Z" />
    </GlyphDisc>
  );
}

const LOCK = { Icon: LockDiscIcon, size: 20 };
const CLOUD = { Icon: CloudDiscIcon, size: 20, columnText: "Cloud-only", className: styles.lockGrey };

const BADGES = byLocale<Partial<Record<IndexStatus, Badge>>>(() => ({
  indexing: { label: t("正在索引"), Icon: LoaderCircle, size: 18, strokeWidth: 3, className: styles.indexing },
  paused: { label: t("已暂停"), Icon: CirclePause, size: 18, strokeWidth: 2.5, className: styles.paused },
  waiting: { label: t("等待索引时段"), Icon: Clock, size: 18, strokeWidth: 2.5, className: styles.paused },
  indexed: { label: t("已索引"), Icon: CircleCheck, size: 18, className: styles.indexed },
  failed: { label: t("无法索引"), Icon: CircleAlert, size: 18, className: styles.failed },
  partlyIndexed: { label: t("部分已索引"), Icon: PartlyIcon, size: 20, className: styles.partly },
  partlyCloudOnly: {
    label: t("部分已索引，部分文件仅在云端"),
    columnText: t("部分已索引"),
    Icon: PartlyIcon,
    size: 20,
    className: styles.partly,
  },
  unindexable: { label: t("系统文件夹，不会索引"), columnText: t("已排除"), ...LOCK, className: styles.lockGrey },
  excluded: { label: t("已排除"), ...LOCK, className: styles.lockGrey },
}));

const LOCKED = byLocale<Badge>(() => ({ label: t("无法打开"), ...LOCK, className: styles.lock }));

const CLOUD_FILE = byLocale<Badge>(() => ({ label: t("仅在云端的文件，未索引"), ...CLOUD }));
const CLOUD_FOLDER = byLocale<Badge>(() => ({ label: t("仅在云端的文件，未索引"), ...CLOUD }));

export const PRIVACY_TIP = byLocale(() => t("没有访问权限"));
const NOT_ALLOWED = byLocale<Badge>(() => ({ label: PRIVACY_TIP(), columnText: t("无权限"), ...LOCK, className: styles.lock }));

function badgeOf(entry: Entry): Badge | null {
  if (!entry.readable) return entry.privacy ? NOT_ALLOWED() : LOCKED();
  if (entry.index === "cloudOnly") return entry.kind === "file" ? CLOUD_FILE() : CLOUD_FOLDER();
  return BADGES()[entry.index] ?? null;
}

export function statusText(entry: Entry): string | null {
  if (entry.readable && entry.index === "typeNotIndexed") return entry.category ? typeOffTip(entry.category) : NO_TYPES_TIP();
  return badgeOf(entry)?.label ?? null;
}

export function statusColumnText(entry: Entry): string | null {
  if (entry.readable && entry.index === "typeNotIndexed") return entry.category ? t("类型未索引") : null;
  const badge = badgeOf(entry);
  return badge ? (badge.columnText ?? badge.label) : null;
}

export function StatusBadge({ entry }: { entry: Entry }) {
  const badge = badgeOf(entry);
  const badgeElement = useRef<HTMLSpanElement>(null);
  const spinning = badge?.className === styles.indexing;
  useLayoutEffect(() => {
    if (!spinning) return;
    badgeElement.current?.getAnimations({ subtree: true }).forEach((animation) => (animation.startTime = 0));
  }, [spinning]);
  if (!badge) return null;
  const { Icon, label } = badge;
  return (
    <span ref={badgeElement} className={cx(styles.badge, badge.className)} role="img" aria-label={label} data-tooltip={label}>
      <Icon size={badge.size} strokeWidth={badge.strokeWidth} />
    </span>
  );
}
