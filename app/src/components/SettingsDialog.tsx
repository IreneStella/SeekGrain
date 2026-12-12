import { useLiveText } from "../i18n/liveText";
import { LanguageSelect } from "./LanguageSelect";
import { byLocale, locale, t } from "../i18n";
import { useEffect, useId, useRef, useState, type ReactNode } from "react";
import { X } from "lucide-react";
import { cx } from "../cx";
import { modifierLabels, keyLabel, hotkeyMissedText, recordingHint, RECORDING_HELP } from "../hotkey";
import { platform } from "../platform";
import type { HotkeyParts } from "../api";
import { useGpuAcceleration } from "../useGpuAcceleration";
import { useSearchHotkey } from "../useSearchHotkey";
import { useTheme, type ThemeChoice } from "../theme";
import { api, errorText, gpuCheckNote, type IndexFailures, type IndexHours, type PrivacyStatus, type Settings, type TrayClick } from "../api";
import { failureText } from "../failureText";
import { ConfirmDialog } from "./ConfirmDialog";
import { ModelPicker } from "./ModelPicker";
import { Button } from "./Button";
import { useSwitchSetting } from "../useSwitchSetting";
import { hasUpdate, type useUpdateStatus } from "../useUpdateStatus";
import { Reveal } from "./Reveal";
import { ShiftingButton } from "./ShiftingButton";
import { Segmented, type Segment } from "./Segmented";
import { IconButton } from "./IconButton";
import { Keycaps } from "./Keycaps";
import { Modal } from "./Modal";
import { ShortcutField } from "./ShortcutField";
import { Switch } from "./Switch";
import styles from "./SettingsDialog.module.css";

interface Props {
  open: boolean;
  onClose: () => void;
  update: ReturnType<typeof useUpdateStatus>;
  onOpenUpdate: () => void;
}

export function SettingsDialog({ open, onClose, update, onOpenUpdate }: Props) {
  const titleId = useId();
  const gpu = useGpuAcceleration();
  const fullSpeed = useSwitchSetting(readFullSpeed, writeFullSpeed);
  const signIn = useSwitchSetting(readSignIn, writeSignIn, open);
  const hotkey = useSearchHotkey(open);
  const close = () => {
    if (!hotkey.isRecording()) onClose();
  };
  return (
    <Modal open={open} onClose={close} className={styles.dialog} labelledBy={titleId} focusCard modeless>
      {open && (
        <div className={styles.content}>
          <header className={styles.header}>
            <h2 id={titleId} className={styles.title}>{t("设置")}</h2>
            <IconButton label={t("关闭设置")} onClick={onClose}>
              <X size={18} aria-hidden />
            </IconButton>
          </header>
          <div className={styles.body}>
            <Group title={t("常规")}>
              <LanguageRow />
              <ThemeRow />
              <SwitchRow title={t("开机时启动")} description={t("登录 Windows 后在后台启动寻微。")} {...signIn} />
              <TrayClickRow open={open} />
            </Group>
            <Group title={t("快捷键")}>
              <HotkeyRow {...hotkey} />
              <KeysRow />
            </Group>
            <Group title={t("索引")}>
              <Row title="EmbeddingGemma 2" control={() => <ModelPicker />} />
              <GpuRow {...gpu} />
              <SwitchRow title={t("以全速开始索引")} description={t("更快，但索引时占用更多资源。")} {...fullSpeed} />
              <IndexHoursRow open={open} />
            </Group>
            <PrivacyGroup open={open} />
            <Group title={t("关于")}>
              <VersionRow {...update} onOpenUpdate={onOpenUpdate} />
              <Row
                title={t("来源与署名")}
                note={t("寻微基于 Mesa（Biant Shkololli，MIT 许可）二次开发，部分实现改编自 DigUp 与 DigUp-RS（Abdur Rahim，MIT 许可）。寻微与上述项目及其作者没有官方关联。完整许可证见窗口角落的“许可证”。")}
                control={() => null}
              />
            </Group>
          </div>
        </div>
      )}
    </Modal>
  );
}

const countFormat = byLocale(() => new Intl.NumberFormat(locale()));

function LanguageRow() {
  return <Row title={t("界面语言")} control={() => <LanguageSelect />} />;
}

function PrivacyGroup({ open }: { open: boolean }) {
  const [status, setStatus] = useState<PrivacyStatus | null>(null);
  const [asked, setAsked] = useState(false);
  const [clearing, setClearing] = useState(false);
  const [said, setSaid] = useLiveText();
  const [failures, setFailures] = useState<IndexFailures | null>(null);
  useEffect(() => {
    if (!open) return;
    api
      .privacyStatus()
      .then(setStatus)
      .catch(() => {});
    api
      .indexFailures(200)
      .then(setFailures)
      .catch(() => {});
  }, [open]);
  const clear = async () => {
    setAsked(false);
    setClearing(true);
    setSaid(null);
    try {
      const { left } = await api.clearIndexData();
      setFailures(null);
      setSaid(() => left.length === 0 ? t("已清除全部索引数据。") : t("已清除，但以下内容未能删除：{0}", left.join("；")));
    } catch (e) {
      setSaid(() => t("未能清除：{0}", String(e)));
    } finally {
      setClearing(false);
    }
  };
  const reader = status?.readerIndexing ?? null;
  const readerNote =
    reader === null
      ? t("尚未启动（首次解析文件时启动）。")
      : "Ok" in reader
        ? t("已启用并经回读校验：低完整性级别、作业对象（内存上限、禁止创建子进程、禁止剪贴板与窗口访问）。这不是完整沙箱：解析进程仍可读取您有权读取的文件。")
        : t("未能启用安全限制，因此不解析任何文件：{0}", reader.Err);
  return (
    <Group title={t("隐私与数据")}>
      <Row
        title={t("读取范围")}
        description={t("只读取您选择的文件夹；不跟随其中的符号链接和目录联接。密钥、证书、密码库、凭据文件及 .ssh、.gnupg 等文件夹从不读取、不生成预览。")}
        control={() => null}
      />
      <Row title={t("文件解析进程")} description={readerNote} control={() => null} />
      <Row
        title={t("资源占用")}
        description={
          status
            ? t("搜索模型：{0}；文字识别：{1}。闲置 {2} 分钟后自动释放内存和显存，下次搜索或读取文件时重新加载。", status.modelLoaded ? t("已加载") : t("未加载"), status.ocrLoaded ? t("已加载") : t("未加载"), status.releaseAfterMinutes)
            : " "
        }
        control={() => null}
      />
      <Row
        title={t("网络")}
        description={
          status?.modelDownloadApproved
            ? t("仅在您同意后从 Hugging Face 下载模型（下载后校验 SHA-256）。不检查更新，不发送任何数据。")
            : t("尚未同意下载模型。不检查更新，不发送任何数据。")
        }
        control={() => null}
      />
      <Row
        title={t("索引数据")}
        description={status ? t("保存在 {0}", status.dataDir) : "\u00a0"}
        note={said ?? undefined}
        control={() => (
          <Button variant="dangerOutline" className={styles.rowButton} onClick={() => setAsked(true)} disabled={clearing}>
            {clearing ? t("正在清除…") : t("清除全部索引数据")}
          </Button>
        )}
      />
      <Row
        title={t("无法索引的文件")}
        description={
          failures === null || failures.count === 0
            ? t("没有。损坏、被截断、加密或无法解码的文件会列在这里，并说明原因。")
            : t("{0} 个文件无法读取或无法生成向量，不会出现在语义搜索结果中。", countFormat().format(failures.count))
        }
        note={
          failures && failures.count > 0 ? (
            <details className={styles.failures}>
              <summary>{t("查看列表")}{failures.count > failures.files.length ? t("（前 {0} 个）", failures.files.length) : ""}</summary>
              <ul>
                {failures.files.map((file) => (
                  <li key={file.path}>
                    <span className={styles.failedPath} title={file.path}>
                      {file.path}
                    </span>
                    <span className={styles.failedReason}>{failureText(file.reason)}</span>
                  </li>
                ))}
              </ul>
            </details>
          ) : undefined
        }
        control={() => null}
      />
      <ConfirmDialog
        open={asked}
        title={t("清除全部索引数据？")}
        confirmLabel={t("清除")}
        danger
        onCancel={() => setAsked(false)}
        onConfirm={clear}
      >
        <p>{t("将停止索引，并删除寻微从文件中得到的全部数据：文件列表、段落与 OCR 文字、向量、缩略图缓存和日志。")}</p>
        <p>{t("您的文件本身不会被改动。设置、排除规则和已下载的模型会保留。")}</p>
      </ConfirmDialog>
    </Group>
  );
}

function Group({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className={styles.group}>
      <h3 className={styles.groupTitle}>{title}</h3>
      <div className={styles.rows}>{children}</div>
    </section>
  );
}

interface RowProps {
  title: string;
  description?: string;
  note?: ReactNode;
  control: (ids: { labelledBy: string; describedBy: string }) => ReactNode;
  disabled?: boolean;
}

function Row({ title, description, note, control, disabled }: RowProps) {
  const titleId = useId();
  const textId = useId();
  return (
    <div className={cx(styles.row, disabled && styles.disabled)} data-setting-row>
      <div className={styles.text}>
        <div id={titleId} className={styles.rowTitle}>
          {title}
        </div>
        <div id={textId} className={styles.description}>
          {description}
          {note && <span className={styles.note}>{note}</span>}
        </div>
      </div>
      {control({ labelledBy: titleId, describedBy: textId })}
    </div>
  );
}

const THEMES = byLocale<Segment<ThemeChoice>[]>(() => ([
  { value: "light", label: t("浅色") },
  { value: "dark", label: t("深色") },
  { value: "system", label: t("跟随系统") },
]));

function ThemeRow() {
  const [theme, setTheme] = useTheme();
  return (
    <Row
      title={t("主题")}
      description={t("“跟随系统”与 Windows 的设置一致。")}
      control={(ids) => <Segmented segments={THEMES()} value={theme} onChange={setTheme} slide="var(--theme-fade)" {...ids} />}
    />
  );
}

const readFullSpeed = (settings: Settings) => settings.alwaysFullSpeed;
const writeFullSpeed = (enabled: boolean) => api.setAlwaysFullSpeed(enabled);
const readSignIn = (settings: Settings) => settings.startAtSignIn;
const writeSignIn = (enabled: boolean) => api.setStartAtSignIn(enabled);

function SwitchRow({ title, description, enabled, pending, error, change }: { title: string; description: string } & ReturnType<typeof useSwitchSetting>) {
  return (
    <>
      <Row
        title={title}
        description={description}
        control={(ids) =>
          enabled === null ? (
            <span className={styles.switchSpace} aria-hidden />
          ) : (
            <Switch checked={pending ?? enabled} disabled={pending !== null} onChange={change} {...ids} />
          )
        }
      />
      <SettingError error={error} />
    </>
  );
}


function useChainedSetting<T>(open: boolean, read: (settings: Settings) => T, write: (value: T) => Promise<T>) {
  const [value, setValue] = useState<T | undefined>(undefined);
  const [error, setError] = useLiveText();
  const chain = useRef<Promise<unknown>>(Promise.resolve());
  const asked = useRef(0);
  useEffect(() => {
    if (!open) return;
    let cancelled = false;
    api
      .getSettings()
      .then((settings) => !cancelled && setValue(read(settings)))
      .catch((e) => !cancelled && setError(() => t("无法读取设置。{0}", errorText(e))));
    return () => {
      cancelled = true;
    };
  }, [open]);
  const change = (next: T) => {
    const mine = ++asked.current;
    setError(null);
    setValue(next);
    chain.current = chain.current
      .then(() => write(next))
      .then(
        (kept) => mine === asked.current && setValue(kept),
        (e) => {
          if (mine !== asked.current) return;
          setError(errorText(e));
          api
            .getSettings()
            .then((settings) => mine === asked.current && setValue(read(settings)))
            .catch(() => {});
        },
      );
  };
  return { value, error, change };
}

const TRAY_CLICKS = byLocale<Segment<TrayClick>[]>(() => ([
  { value: "window", label: t("主窗口") },
  { value: "search", label: t("搜索框") },
]));
const readTrayClick = (settings: Settings) => settings.trayClick;
const writeTrayClick = (click: TrayClick) => api.setTrayClick(click).then(() => click);

function TrayClickRow({ open }: { open: boolean }) {
  const { value, error, change } = useChainedSetting(open, readTrayClick, writeTrayClick);
  return (
    <>
      <Row
        title={t("点击托盘图标时打开")}
        description={t("右键菜单中两者都可以打开，并显示索引状态。")}
        control={(ids) =>
          value === undefined ? null : <Segmented segments={TRAY_CLICKS()} value={value} onChange={change} {...ids} />
        }
      />
      <SettingError error={error} />
    </>
  );
}

const DEFAULT_HOURS: IndexHours = { start: 60, end: 420 };
const clock = (minute: number) => `${String(Math.floor(minute / 60)).padStart(2, "0")}:${String(minute % 60).padStart(2, "0")}`;
const readHours = (settings: Settings) => settings.indexHours;
const writeHours = (hours: IndexHours | null) => api.setIndexHours(hours);

function hoursNote(hours: IndexHours | null): string {
  if (!hours) return t("随时索引。开启后，只在设定的时段内索引，其余时间暂停；搜索不受影响。");
  if (hours.start === hours.end) return t("开始与结束相同：全天都可以索引。");
  const night = hours.end < hours.start ? t("（跨午夜）") : "";
  return t("只在每天 {0}–{1}{2}索引，其余时间暂停；搜索不受影响。", clock(hours.start), clock(hours.end), night ? night : " ");
}

function IndexHoursRow({ open }: { open: boolean }) {
  const { value, error, change } = useChainedSetting(open, readHours, writeHours);
  const [last, setLast] = useState<IndexHours>(DEFAULT_HOURS);
  if (value && (value.start !== last.start || value.end !== last.end)) setLast(value);
  const on = value != null;
  const times = value ?? last;
  return (
    <>
      <Row
        title={t("索引时段")}
        description={value === undefined ? " " : hoursNote(value)}
        control={(ids) =>
          value === undefined ? (
            <span className={styles.switchSpace} aria-hidden />
          ) : (
            <span className={styles.controls}>
              <Reveal show={on} from="right">
                <span className={styles.hours}>
                  <HourPicker label={t("开始时间")} value={times.start} onChange={(start) => change({ ...times, start })} />
                  <span aria-hidden>–</span>
                  <HourPicker label={t("结束时间")} value={times.end} onChange={(end) => change({ ...times, end })} />
                </span>
              </Reveal>
              <Switch checked={on} onChange={(next) => change(next ? last : null)} {...ids} />
            </span>
          )
        }
      />
      <SettingError error={error} />
    </>
  );
}

const HOURS = Array.from({ length: 48 }, (_, i) => i * 30);

function HourPicker({ label, value, onChange }: { label: string; value: number; onChange: (minute: number) => void }) {
  const choices = HOURS.includes(value) ? HOURS : [...HOURS, value].sort((a, b) => a - b);
  return (
    <select className={styles.hourPicker} aria-label={label} value={value} onChange={(e) => onChange(Number(e.target.value))}>
      {choices.map((minute) => (
        <option key={minute} value={minute}>
          {clock(minute)}
        </option>
      ))}
    </select>
  );
}

function HotkeyRow(hotkey: ReturnType<typeof useSearchHotkey>) {
  const chosenIn = hotkey.status?.chosenIn;
  if (chosenIn?.kind === "desktop") return <DesktopHotkeyRow active={hotkey.status?.active ?? null} />;
  if (chosenIn?.kind === "unavailable") return <UnavailableHotkeyRow desktop={chosenIn.desktop} />;
  return <RecordedHotkeyRow {...hotkey} />;
}

function DesktopHotkeyRow({ active }: { active: HotkeyParts | null }) {
  return (
    <Row
      title={t("打开搜索")}
      description={t("在电脑上任何地方唤出搜索。")}
      note={t("请在桌面环境的键盘设置中修改。")}
      control={() => (active ? <Keycaps keys={active.keys} /> : <span className={styles.none}>{t("无")}</span>)}
    />
  );
}

function UnavailableHotkeyRow({ desktop }: { desktop: string | null }) {
  const why = desktop ? t("寻微无法在 Wayland 的 {0} 中设置快捷键。", desktop) : t("寻微无法在当前 Wayland 会话中设置快捷键。");
  return (
    <Row
      title={t("打开搜索")}
      note={why}
      disabled
      control={(ids) => (
        <ShortcutField
          listening={false}
          live={[]}
          refusedLast={false}
          prompt=""
          disabled
          label={t("搜索快捷键：无。{0}", why)}
          describedBy={ids.describedBy}
          tooltip={why}
          onClick={() => {}}
        >
          <span className={styles.none}>None</span>
        </ShortcutField>
      )}
    />
  );
}

function RecordedHotkeyRow({ status, recording, held, refused, refusedWhy, notice, chosen, error, saving, field, start, cancel }: ReturnType<typeof useSearchHotkey>) {
  const active = status?.active ?? null;
  const key = refused ?? chosen;
  const live = [...modifierLabels(held, platform), ...(key ? [keyLabel(key)] : [])];
  const note = recording
    ? refusedWhy ?? recordingHint(held, false) ?? RECORDING_HELP()
    : status?.missed
      ? t("{0}请点击右侧换一个组合键。", hotkeyMissedText(status))
      : [notice, status?.caution].filter(Boolean).join("") || undefined;

  return (
    <>
      <Row
        title={t("打开搜索")}
        description={t("在电脑上任何地方唤出搜索。")}
        note={note && <span aria-live="polite" className={refusedWhy && recording ? styles.noteFailure : undefined}>{note}</span>}
        control={(ids) => (
          <ShortcutField
            ref={field}
            listening={recording}
            live={live}
            idleKeys={active?.keys}
            refusedLast={refused !== null}
            prompt={t("请按下快捷键")}
            disabled={!status}
            label={recording ? t("正在录制新的快捷键。请按下组合键，或按 Esc 取消。") : t("搜索快捷键：{0}。点击修改。", active?.name ?? t("无"))}
            describedBy={ids.describedBy}
            tooltip={recording ? t("Esc 取消 · Backspace 恢复默认") : t("点击修改")}
            onClick={(e) => {
              if (saving) return;
              if (recording) cancel();
              else start(e.detail === 0);
            }}
          >
            {status ? active ? <Keycaps keys={active.keys} /> : <span className={styles.none}>{t("无")}</span> : null}
          </ShortcutField>
        )}
      />
      <SettingError error={error} />
    </>
  );
}

const KEYS = byLocale<[string[][], string][]>(() => ([
  [[["↑"], ["↓"], ["←"], ["→"]], t("在结果之间移动（按住 Shift 连选）")],
  [[["Enter"]], t("打开选中的文件（PDF 到找到的页，音视频到找到的时间，如果打开它的程序支持）")],
  [[["Space"]], t("预览选中的结果")],
  [[["Ctrl", "Enter"]], t("在文件夹中显示")],
  [[["Ctrl", "A"], ["Ctrl", "Shift", "A"]], t("全选结果 / 取消选择")],
  [[["Ctrl", "C"], ["Ctrl", "Shift", "C"]], t("复制选中的文件 / 复制其路径")],
  [[["←"], ["→"]], t("在预览中翻页")],
  [[["Esc"]], t("取消选择、清空搜索或关闭预览")],
]));

function KeysRow() {
  return (
    <div className={styles.keysRow} data-setting-row>
      <div className={styles.rowTitle}>{t("搜索窗口中的按键")}</div>
      <dl className={styles.keyList}>
        {KEYS().map(([combos, what]) => (
          <div key={what} className={styles.keyItem}>
            <dt>
              {combos.map((keys, i) => (
                <Keycaps key={i} keys={keys} compact />
              ))}
            </dt>
            <dd>{what}</dd>
          </div>
        ))}
      </dl>
    </div>
  );
}

function GpuRow({ enabled, gpu, sharedGpu, check, pending, error, change }: ReturnType<typeof useGpuAcceleration>) {
  const on = pending ?? (enabled === true && gpu != null);
  const known = enabled !== null && gpu !== undefined;
  const disabled = !known || gpu === null || pending !== null;

  const checkNote = on ? gpuCheckNote(check) : null;
  const note = !known ? "\u00a0" : checkNote ? checkNote : gpu ? t("使用显卡“{0}”。", gpu) : sharedGpu ? t("集成显卡上不可用。") : t("未找到可用的显卡。");

  return (
    <>
      <Row
        title={t("GPU 加速")}
        note={note}
        disabled={sharedGpu !== null}
        control={(ids) =>
          known ? (
            <Switch checked={on} disabled={disabled} onChange={change} {...ids} />
          ) : (
            <span className={styles.switchSpace} aria-hidden />
          )
        }
      />
      <SettingError error={error} />
    </>
  );
}

function VersionRow({ status, check, onOpenUpdate }: ReturnType<typeof useUpdateStatus> & { onOpenUpdate: () => void }) {
  const checking = useHeldOn(status?.state === "checking", CHECKING_AT_LEAST_MS);
  const found = hasUpdate(status) && !checking;
  // SeekGrain: no update service; the row shows the version and where the app comes from.
  const note = !status ? "\u00a0" : found ? t("寻微 {0}（可更新到 {1}）", status.current, status.version ?? "") : t("寻微 {0} · 基于 Mesa（MIT）开发", status.current);
  const failure = status?.available && !found && !checking ? status.error : null;
  const [lastFailure, setLastFailure] = useState(failure);
  if (failure && failure !== lastFailure) setLastFailure(failure);
  return (
    <Row
      title={t("版本")}
      note={<ChangingText text={note} />}
      control={() =>
        status?.available && (
          <span className={styles.controls}>
            <Reveal show={failure !== null} from="right">
              <span className={styles.failure} role="alert">
                {lastFailure}
              </span>
            </Reveal>
            <ShiftingButton
              variant={found ? "primary" : "neutral"}
              className={styles.rowButton}
              label={checking ? t("正在检查…") : found ? t("更新…") : t("立即检查")}
              onClick={found ? onOpenUpdate : check}
              disabled={checking}
            />
          </span>
        )
      }
    />
  );
}

const CHECKING_AT_LEAST_MS = 600;

function useHeldOn(on: boolean, ms: number): boolean {
  const [held, setHeld] = useState(false);
  const since = useRef(0);
  useEffect(() => {
    if (on) {
      since.current = performance.now();
      setHeld(true);
      return;
    }
    const left = ms - (performance.now() - since.current);
    if (left <= 0) {
      setHeld(false);
      return;
    }
    const timer = setTimeout(() => setHeld(false), left);
    return () => clearTimeout(timer);
  }, [on, ms]);
  return on || held;
}

function ChangingText({ text }: { text: string }) {
  const [first] = useState(text);
  const [changed, setChanged] = useState(false);
  if (text !== first && !changed) setChanged(true);
  return (
    <span key={text} className={changed ? styles.arrive : undefined}>
      {text}
    </span>
  );
}

function SettingError({ error }: { error: string | null }) {
  return (
    error && (
      <div className={styles.error} role="alert">
        {error}
      </div>
    )
  );
}
