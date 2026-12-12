import { useLiveText } from "../i18n/liveText";
import { byLocale, locale, t } from "../i18n";
import { useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { DatabaseZap, FolderPlus, Info, Search, Trash2 } from "lucide-react";
import { api, errorText, type Category, type Overview, type Progress } from "../api";
import { Button } from "../components/Button";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { IndexHeader } from "../components/IndexHeader";
import { IndexedFolders } from "../components/IndexedFolders";
import { SimpleProgress } from "../components/SimpleProgress";
import { TypeTiles } from "../components/TypeTiles";
import { DEFAULT_TYPES, TYPE_ORDER, describeTypes, hasNewTypes, typesToIndex } from "../indexTypes";
import { HINT_DELAY_MS, hasShownBackgroundHint, markBackgroundHintShown } from "../backgroundHint";
import { SWITCH_NAME } from "../indexView";
import { MAIN_HIDDEN } from "../events";
import { useTauriEvent } from "../useTauriEvent";
import { changeWithTransition } from "../viewTransition";
import { useIndexedTypes } from "../useIndexedTypes";
import { cx } from "../cx";
import styles from "./SimpleIndexScreen.module.css";

type Mode = "setup" | "running" | "idle";

interface Props {
  onBack: () => void;
  onAdvanced: () => void;
  onSearch: () => void;
  overview: Overview | null;
  secondsLeft: number | null;
  onRefresh: () => Promise<void>;
  active: boolean;
}

export function SimpleIndexScreen({
  onBack,
  onAdvanced,
  onSearch,
  overview,
  secondsLeft,
  onRefresh: refresh,
  active,
}: Props) {
  const progress = overview?.progress ?? null;
  const indexed = useIndexedTypes(active);
  const [picked, setPicked] = useState<Category[]>(DEFAULT_TYPES);
  const [starting, setStarting] = useState(false);
  const [error, setError] = useLiveText();

  const running = progress !== null;
  const nothingIndexed = overview?.empty ?? true;
  const ready = overview !== null && indexed.types !== null;
  const mode: Mode = running ? "running" : nothingIndexed ? "setup" : "idle";
  const indexedTypes = indexed.types ?? [];
  const [settled, setSettled] = useState(false);
  const [shown, setShown] = useState<Mode>(mode);
  const view = settled ? shown : mode;
  useEffect(() => {
    if (ready && !settled) {
      setShown(mode);
      setSettled(true);
    }
  }, [ready, settled, mode]);
  useEffect(() => {
    if (!settled || mode === shown) return;
    if (active && shown === "setup" && mode === "running") changeWithTransition(() => setShown(mode), { onlyMorph: true });
    else setShown(mode);
  }, [settled, mode, shown, active]);
  // The hint says indexing carries on in the background, so it waits out pauses (and hides during them).
  const paused = progress?.paused ?? false;
  const [hint, setHint] = useState(false);
  useEffect(() => {
    if (view !== "running") {
      setHint(false);
      return;
    }
    if (!active || paused || hint || hasShownBackgroundHint()) return;
    const timer = setTimeout(() => {
      markBackgroundHintShown();
      setHint(true);
    }, HINT_DELAY_MS);
    return () => clearTimeout(timer);
  }, [view, active, paused, hint]);

  const chosenTypes = indexed.types;
  useEffect(() => {
    if (mode === "setup") setPicked(chosenTypes ?? DEFAULT_TYPES);
    else if (mode === "idle") setPicked([]);
  }, [mode, chosenTypes]);

  const [chosen, setChosen] = useState<string[]>([]);
  const choose = async () => {
    setError(null);
    try {
      const picked = await open({ directory: true, multiple: true, title: t("选择要索引的文件夹") });
      const paths = picked === null ? [] : Array.isArray(picked) ? picked : [picked];
      if (paths.length > 0) setChosen((now) => [...now, ...paths.filter((path) => !now.includes(path))]);
    } catch (e) {
      setError(errorText(e));
    }
  };

  useEffect(() => {
    if (running) setStarting(false);
  }, [running]);

  const [stopAsked, setStopAsked] = useState(false);
  const [stopping, setStopping] = useState(false);
  const stop = async () => {
    setStopAsked(false);
    setStopping(true);
    setError(null);
    try {
      await api.stopIndexing();
      await refresh();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setStopping(false);
    }
  };

  const [removeAsked, setRemoveAsked] = useState(false);
  const [removing, setRemoving] = useState(false);
  useTauriEvent(MAIN_HIDDEN, () => setRemoveAsked(false));
  const removeIndex = async () => {
    setRemoveAsked(false);
    setRemoving(true);
    setError(null);
    try {
      const { indexed: roots } = await api.indexLists();
      await api.removeFromIndex(roots.map((root) => root.path));
      await refresh();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setRemoving(false);
    }
  };

  const toggle = (type: Category) =>
    setPicked((now) => (now.includes(type) ? now.filter((t) => t !== type) : [...now, type]));

  const start = async () => {
    setStarting(true);
    setError(null);
    try {
      if (mode === "setup") {
        await indexed.set(picked);
        await api.addToIndex(chosen);
        setChosen([]);
      } else {
        await indexed.set(typesToIndex(indexedTypes, picked, false));
      }
      await refresh();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setStarting(false);
    }
  };

  const everyType = TYPE_ORDER.every((type) => indexedTypes.includes(type));
  const checked = mode === "idle" ? typesToIndex(indexedTypes, picked, false) : picked;
  const canStart = mode === "setup" ? picked.length > 0 && chosen.length > 0 : hasNewTypes(indexedTypes, picked);
  const named = active ? { viewTransitionName: SWITCH_NAME } : undefined;

  return (
    <div className={styles.page}>
      <header className={styles.bar}>
        <IndexHeader onBack={onBack} />
      </header>

      <div className={styles.scroll}>
        <div className={styles.content}>
          <section className={styles.explainer}>
            <p className={styles.lead}>{t("文件需要先建立索引才能被搜索。")}</p>
            <p>{t("建立索引可能需要一些时间，请只选择需要搜索的内容。")}</p>
          </section>

          <div className={styles.stage}>
          <div className={styles.cardsAndNote}>
            <section className={styles.card} aria-busy={!ready}>
              {ready && view === "running" && progress && (
                <>
                  <h2 className={styles.cardTitle}>{titleOf(progress)}</h2>
                  <div className={styles.middle}>
                    <SimpleProgress progress={progress} secondsLeft={secondsLeft} onScreen={active} onRefresh={refresh} onError={setError} />
                    {hint && !paused && (
                      <p className={styles.hint}>
                        <Info size={16} aria-hidden />
                        <span>{t("可以关闭此窗口，索引会在后台继续进行。")}{" "}
                          <button type="button" className={styles.hintLink} onClick={onSearch}>{t("搜索已索引的内容")}<Search size={13} aria-hidden />
                          </button>
                        </span>
                      </p>
                    )}
                  </div>
                  <div className={styles.foot}>
                    <div className={styles.footActions}>
                      {!progress.updating && !progress.refining && (
                        <Button variant="dangerOutline" onClick={() => setStopAsked(true)} disabled={stopping}>{t("停止索引")}</Button>
                      )}
                      <Button variant="secondary" onClick={onAdvanced} style={named}>{t("在高级视图中查看详情")}</Button>
                    </div>
                  </div>
                </>
              )}

              {ready && view === "setup" && (
                <>
                  <h2 className={styles.cardTitle}>{t("选择要索引的文件夹")}</h2>
                  <p className={styles.cardText}>{t("寻微只读取您选择的文件夹，并跳过密钥、证书、密码库等敏感文件。要索引的类型：")}</p>
                  <TypeTiles checked={checked} locked={[]} disabled={starting} onToggle={toggle} />
                  {chosen.length > 0 && (
                    <ul className={styles.chosen}>
                      {chosen.map((path) => (
                        <li key={path}>
                          <span title={path}>{path}</span>
                          <button
                            type="button"
                            className={styles.hintLink}
                            onClick={() => setChosen((now) => now.filter((each) => each !== path))}
                          >{t("移除")}</button>
                        </li>
                      ))}
                    </ul>
                  )}
                  <div className={styles.actions}>
                    <Button variant="secondary" onClick={choose} disabled={starting}>
                      <FolderPlus size={16} aria-hidden />
                      {chosen.length > 0 ? t("再添加文件夹…") : t("选择文件夹…")}
                    </Button>
                    <Button variant="primary" onClick={start} disabled={!canStart || starting}>
                      <DatabaseZap size={16} aria-hidden />
                      {starting ? t("正在开始…") : t("开始索引")}
                    </Button>
                  </div>
                </>
              )}

              {ready && view === "idle" && (
                <>
                  <h2 className={styles.cardTitle}>{t("你的索引")}</h2>
                  <p className={styles.cardText}>
                    {everyType ? t("所有类型的文件都已纳入索引。") : t("{0}勾选更多类型即可加入。", indexedSentence(indexedTypes))}
                  </p>
                  <TypeTiles checked={checked} locked={indexedTypes} disabled={starting} onToggle={toggle} />
                  <div className={cx(styles.actions, styles.buttonPair)}>
                    <Button variant="dangerOutline" onClick={() => setRemoveAsked(true)} disabled={starting || removing}>
                      <Trash2 size={16} aria-hidden />
                      {removing ? t("正在移除…") : t("移除全部索引")}
                    </Button>
                    <Button
                      variant="primary"
                      onClick={start}
                      disabled={!canStart || starting}
                      data-tooltip={everyType ? t("所有文件都已纳入索引。") : undefined}
                    >
                      <DatabaseZap size={16} aria-hidden />
                      {starting ? t("正在开始…") : t("加入索引")}
                    </Button>
                  </div>
                </>
              )}

              {error && (
                <p className={styles.error} role="alert">
                  {error}
                </p>
              )}
            </section>

            
            {ready && view !== "setup" && <IndexedFolders active={active} overview={overview} onChanged={refresh} />}

            {ready && (
              <div className={cx(styles.advanced, view === "running" && styles.advancedAway)} inert={view === "running"}>
                <p>{t("在高级视图中可以逐个浏览文件夹和文件的索引状态。")}</p>
                <Button variant="secondary" onClick={onAdvanced} style={view === "running" ? undefined : named}>{t("高级视图")}</Button>
              </div>
            )}
          </div>
          </div>
        </div>
      </div>

      <ConfirmDialog
        open={stopAsked}
        title={t("停止索引？")}
        confirmLabel={t("停止索引")}
        danger
        onCancel={() => setStopAsked(false)}
        onConfirm={stop}
      >
        <p>{t("将停止索引，并移除目前已索引的内容。文件本身不会被改动。")}</p>
      </ConfirmDialog>

      <ConfirmDialog
        open={removeAsked}
        title={t("移除全部索引？")}
        confirmLabel={t("移除全部索引")}
        danger
        onCancel={() => setRemoveAsked(false)}
        onConfirm={removeIndex}
      >
        <p>{t("将从索引中移除全部")}{fileCount().format(overview?.files ?? 0)}{t("个文件。文件本身不会被改动。")}</p>
        <p>{t("所选的文件类型和已排除的项目会保留，方便以后重新索引。")}</p>
      </ConfirmDialog>
    </div>
  );
}

function indexedSentence(types: Category[]): string {
  return t("{0}已纳入索引。", describeTypes(types));
}

const fileCount = byLocale(() => new Intl.NumberFormat(locale()));

function titleOf(progress: Progress): string {
  if (progress.refining) return t("正在完善索引");
  return progress.updating ? t("正在更新索引") : t("正在索引文件");
}
