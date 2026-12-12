import { byLocale, locale, t } from "../i18n";
import { useCallback, useEffect, useRef, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { FolderMinus, FolderPlus, RefreshCw, Undo2, X } from "lucide-react";
import { api, errorText, type Listed, type Lists, type Overview } from "../api";
import { belowOwner, describeAdded, folderName, needsAttention, ownerOf, sayingAlso, type Said } from "../folderReport";
import { useFadingNotice } from "../fadingNotice";
import { MAIN_HIDDEN } from "../events";
import { prefersReducedMotion } from "../motion";
import { useTauriEvent } from "../useTauriEvent";
import { Button } from "./Button";
import { ConfirmDialog } from "./ConfirmDialog";
import { IconButton } from "./IconButton";
import { StatusBadge, statusText } from "./StatusBadge";
import { cx } from "../cx";
import styles from "./IndexedFolders.module.css";

interface Props {
  active: boolean;
  overview: Overview | null;
  onChanged: () => Promise<void>;
}

const RELOAD_AFTER_MS = 600;
const fileCount = byLocale(() => new Intl.NumberFormat(locale()));


export function IndexedFolders({ active, overview, onChanged }: Props) {
  const [lists, setLists] = useState<Lists | null>(null);
  const [counts, setCounts] = useState<Record<string, number>>({});
  const [busy, setBusy] = useState(false);
  const { notice, show, close, shown } = useFadingNotice<Said[]>();
  const [removeAsked, setRemoveAsked] = useState<Listed | null>(null);
  useTauriEvent(MAIN_HIDDEN, () => setRemoveAsked(null));
  const alive = useRef(true);
  useEffect(() => {
    alive.current = true;
    return () => {
      alive.current = false;
    };
  }, []);
  // The latest action: an answer for an older one is not shown.
  const action = useRef(0);

  const say = useCallback((lines: Said[]) => {
    if (lines.length > 0) show(lines, needsAttention(lines));
  }, [show]);

  const loads = useRef(0);
  const load = useCallback(async () => {
    const mine = ++loads.current;
    try {
      const now = await api.indexLists();
      const each = await Promise.all(now.indexed.map((root) => api.countIndexedIn(root.path).catch(() => null)));
      if (!alive.current || mine !== loads.current) return;
      setLists(now);
      setCounts(Object.fromEntries(now.indexed.flatMap((root, i) => (each[i] === null ? [] : [[root.path, each[i]]]))));
    } catch (e) {
      if (!alive.current || mine !== loads.current) return;
      // Said beside the notice shown, not over it (`sayingAlso`).
      const lines = sayingAlso(shown()?.value ?? null, { get text() { return t("无法读取已索引的文件夹。{0}", errorText(e)); }, refused: true });
      if (lines) say(lines);
    }
  }, [say, shown]);

  // Read again as indexing goes on (the counts and states change), but not on every progress tick.
  const files = overview?.files;
  const running = overview?.progress != null;
  const progress = overview?.progress;
  const waitsFor = progress?.paused ? "pause" : progress?.heldUntil ? "hours" : null;
  useEffect(() => {
    if (!active) return;
    const timer = setTimeout(load, RELOAD_AFTER_MS);
    return () => clearTimeout(timer);
  }, [active, load, files, running, waitsFor]);

  const act = async (work: () => Promise<Said[]>) => {
    const mine = ++action.current;
    setBusy(true);
    close();
    try {
      const lines = await work();
      if (alive.current && mine === action.current) say(lines);
      await onChanged();
    } catch (e) {
      if (alive.current && mine === action.current) say([{ text: errorText(e), refused: true }]);
    } finally {
      await load();
      if (alive.current && mine === action.current) setBusy(false);
    }
  };

  const add = () =>
    act(async () => {
      const picked = await open({ directory: true, multiple: true, title: t("添加要索引的文件夹") });
      const paths = picked === null ? [] : Array.isArray(picked) ? picked : [picked];
      if (paths.length === 0) return [];
      return describeAdded(await api.addFolders(paths));
    });

  const rescan = (root: Listed) =>
    act(async () => describeAdded(await api.addFolders([root.path])));

  const excludeIn = (root: Listed) =>
    act(async () => {
      const picked = await open({
        directory: true,
        multiple: true,
        defaultPath: root.path,
        title: t("选择“{0}”中不需要索引的文件夹", folderName(root.path)),
      });
      const paths = picked === null ? [] : Array.isArray(picked) ? picked : [picked];
      if (paths.length === 0) return [];
      const kept = await api.excludeWithin(root.path, paths);
      return [
        {
          get text() { return t("已在“{0}”中排除{1}，其中已索引的内容已移除。", folderName(root.path), kept.map((path) => `“${folderName(path)}”`).join("、")); }, refused: false,
        },
      ];
    });

  const remove = (root: Listed) => {
    setRemoveAsked(null);
    return act(async () => {
      await api.removeFromIndex([root.path]);
      return [{ get text() { return t("已从索引中移除“{0}”。其他文件夹不受影响。", folderName(root.path)); }, refused: false }];
    });
  };

  const stopExcluding = (path: string) =>
    act(async () => {
      await api.stopExcluding([path]);
      return [{ get text() { return t("“{0}”不再排除，将重新纳入索引。", folderName(path)); }, refused: false }];
    });

  const roots = lists?.indexed ?? [];
  const excluded = lists?.excluded ?? [];
  const rootPaths = roots.map((root) => root.path);
  const ownerOfEach = new Map(excluded.map((entry) => [entry.path, ownerOf(entry.path, rootPaths)]));
  const elsewhere = excluded.filter((entry) => ownerOfEach.get(entry.path) === null);

  const excludedRow = (entry: Listed, under: string | null) => (
    <li key={entry.path} className={cx(styles.row, under !== null && styles.within)}>
      <div className={styles.text}>
        <span className={styles.detail} title={entry.path}>
          {under !== null ? t("已排除：{0}", belowOwner(entry.path, under)) : entry.path}
        </span>
      </div>
      <div className={styles.buttons}>
        <IconButton label={t("取消排除")} onClick={() => stopExcluding(entry.path)} disabled={busy}>
          <Undo2 size={16} aria-hidden />
        </IconButton>
      </div>
    </li>
  );

  return (
    <section className={styles.card} aria-labelledby="indexed-folders-title" aria-busy={lists === null || busy}>
      <div className={styles.head}>
        <h2 id="indexed-folders-title" className={styles.title}>{t("已索引的文件夹")}</h2>
        <Button variant="secondary" onClick={add} disabled={busy}>
          <FolderPlus size={16} aria-hidden />{t("添加文件夹…")}</Button>
      </div>

      {lists !== null && roots.length === 0 && <p className={styles.empty}>{t("还没有文件夹。添加后，寻微只读取其中的文件。")}</p>}

      {roots.length > 0 && (
        <ul className={styles.list}>
          {roots.map((root) => {
            const own = excluded.filter((entry) => ownerOfEach.get(entry.path) === root.path);
            return (
              <li key={root.path} className={styles.folder}>
                <div className={styles.row}>
                  <StatusBadge entry={root} />
                  <div className={styles.text}>
                    <span className={styles.name} title={root.path}>
                      {folderName(root.path)}
                    </span>
                    <span className={styles.detail} title={root.path}>
                      {stateOf(root, counts[root.path], own.length)} · {root.path}
                    </span>
                  </div>
                  <div className={styles.buttons}>
                    <IconButton label={t("检查变化")} onClick={() => rescan(root)} disabled={busy || root.missing}>
                      <RefreshCw size={16} aria-hidden />
                    </IconButton>
                    <IconButton label={t("排除其中的文件夹…")} onClick={() => excludeIn(root)} disabled={busy || root.missing}>
                      <FolderMinus size={16} aria-hidden />
                    </IconButton>
                    <IconButton label={t("从索引中移除")} tone="danger" onClick={() => setRemoveAsked(root)} disabled={busy}>
                      <X size={16} aria-hidden />
                    </IconButton>
                  </div>
                </div>
                {own.length > 0 && (
                  <ul className={styles.list} aria-label={t("“{0}”中已排除的文件夹", folderName(root.path))}>
                    {own.map((entry) => excludedRow(entry, root.path))}
                  </ul>
                )}
              </li>
            );
          })}
        </ul>
      )}

      {elsewhere.length > 0 && (
        <>
          <h3 className={styles.subtitle}>{t("其他已排除的位置")}</h3>
          <ul className={cx(styles.list, styles.excluded)}>{elsewhere.map((entry) => excludedRow(entry, null))}</ul>
        </>
      )}

      <NoticeBox lines={notice?.value ?? null} stays={notice?.stays ?? false} onClose={() => notice && close(notice.id)} />

      <ConfirmDialog
        open={removeAsked !== null}
        title={t("从索引中移除“{0}”？", removeAsked ? folderName(removeAsked.path) : "")}
        confirmLabel={t("移除")}
        danger
        onCancel={() => setRemoveAsked(null)}
        onConfirm={() => removeAsked && remove(removeAsked)}
      >
        <p>
          {removeAsked && counts[removeAsked.path] !== undefined
            ? t("将移除这个文件夹中已索引的 {0} 个文件。", fileCount().format(counts[removeAsked.path]))
            : t("将移除这个文件夹中已索引的内容。")}{t("其他文件夹不受影响，文件本身不会被改动。")}</p>
      </ConfirmDialog>
    </section>
  );
}


function NoticeBox({ lines, stays, onClose }: { lines: Said[] | null; stays: boolean; onClose: () => void }) {
  const [kept, setKept] = useState<{ lines: Said[]; stays: boolean } | null>(null);
  const shown = lines !== null;
  useEffect(() => {
    if (lines !== null) setKept({ lines, stays });
    else if (prefersReducedMotion()) setKept(null);
  }, [lines, stays]);
  const now = shown ? { lines, stays } : kept;
  return (
    <div
      className={cx(styles.noticeBox, shown && styles.noticeOpen)}
      onTransitionEnd={(e) => {
        if (e.target === e.currentTarget && !shown) setKept(null);
      }}
      data-notice={shown ? (stays ? "stays" : "fades") : "closed"}
    >
      <div className={styles.noticeInner} inert={!shown}>
        <div className={styles.said} aria-live="polite">
          {now?.lines.map((line, i) => (
            <p key={i} className={cx(styles.line, line.refused && styles.refused)} role={line.refused ? "alert" : undefined}>
              {line.text}
            </p>
          ))}
        </div>
        {now?.stays && (
          <IconButton label={t("关闭提示")} className={styles.noticeClose} onClick={onClose}>
            <X size={14} aria-hidden />
          </IconButton>
        )}
      </div>
    </div>
  );
}

function stateOf(root: Listed, count: number | undefined, excludedInside: number): string {
  if (root.missing) return t("文件夹不存在或无法访问");
  const files = count === undefined ? null : t("{0} 个文件", fileCount().format(count));
  const status = root.index === "indexed" ? null : statusText(root);
  const left = excludedInside > 0 ? t("排除了 {0} 个文件夹", excludedInside) : null;
  return [files, status, left].filter(Boolean).join("，") || t("已索引");
}
