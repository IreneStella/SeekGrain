import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import { t } from "../i18n";
import type { ModelStatus } from "../api";
import { describeDownload } from "../format";
import { Button } from "./Button";
import styles from "./ModelPicker.module.css";

export type Pair = [string, string];
export type Entry = { slot: number; hash: string; kind: string; bytes: number; copied?: boolean };
export type Library = {
  active: Pair;
  default: Pair;
  high: Pair;
  entries: Entry[];
  plan: [string, number, number, number][];
  ocr: number;
  q4: string;
  missing_ocr: [string, number][];
};

export const mib = (bytes: number) => (bytes / 1048576).toFixed(1);
export const equal = (a: Pair, b: Pair) => a[0] === b[0] && a[1] === b[1];

export function estimate(info: Library, pair: Pair) {
  const known = [...info.default, ...info.high];
  const rows = info.plan.filter(([hash]) => !known.includes(hash) || pair.includes(hash));
  const total = rows.reduce((sum, [, bytes]) => sum + bytes, 0)
    + info.entries.reduce((sum, e) => sum + (!known.includes(e.hash) && e.hash === pair[e.slot] ? e.bytes : 0), 0);
  const disk = rows.reduce((sum, [, , , bytes]) => sum + bytes, 0);
  const net = rows.reduce((sum, [, , bytes]) => sum + bytes, 0);
  const missing = info.ocr < 3 || pair.some((hash, i) =>
    (hash === info.default[i] || hash === info.high[i]) && !info.entries.some(e => e.slot === i && e.hash === hash));
  return { total, disk, net, missing };
}

export function Presets({ info, pair, choose, disabled }: {
  info: Library; pair: Pair; choose: (next: Pair) => void; disabled: boolean;
}) {
  const plan = estimate(info, pair);
  return <div className={styles.presets}>
    <div className={styles.choices}>
      {[info.default, info.high].map((option, i) => (
        <button type="button" key={i} aria-pressed={equal(option, pair)} disabled={disabled}
          onClick={() => choose(option)} data-precision={i ? "bf16" : "q8"}>
          <strong>{i ? t("高精度") : t("标准精度（默认）")}</strong>
          <span>{i ? "BF16" : "Q8_0"} · {mib(estimate(info, option).total)} MiB</span>
        </button>
      ))}
    </div>
    <p>{t("体积含主模型、投影和文字识别文件。BF16 占用更多空间，可能需要更多内存和显存，搜索不一定更准或更快。")}</p>
    {plan.missing && <p>{t("预计下载 {0} MiB，另需磁盘空间 {1} MiB（含 100 MiB 余量）。", mib(plan.net), mib(plan.disk + 104857600))}</p>}
  </div>;
}

export function useTransfer() {
  const [running, setRunning] = useState(false);
  const [status, setStatus] = useState<ModelStatus>();
  useEffect(() => {
    if (!running) return;
    let active = true;
    const timer = setInterval(() => {
      invoke<ModelStatus>("model_transfer").then(s => { if (active) setStatus(s); }).catch(() => {
        if (active) setStatus(undefined);
      });
    }, 300);
    return () => { active = false; clearInterval(timer); };
  }, [running]);
  const download = async (pair: Pair) => {
    setStatus(undefined);
    setRunning(true);
    try {
      await invoke("complete_models", { pair, approved: true });
    } finally {
      setRunning(false);
    }
  };
  const progress = running && <div className={styles.transfer} role="status">
    {status?.state === "downloading" ? <>
      <progress value={status.done} max={Math.max(status.total, 1)} />
      {describeDownload(status.done, status.total)}
    </> : t("正在校验下载的文件…")}
    <Button variant="secondary" onClick={() => invoke("cancel_model_transfer")}>{t("取消下载")}</Button>
  </div>;
  return { download, progress };
}
