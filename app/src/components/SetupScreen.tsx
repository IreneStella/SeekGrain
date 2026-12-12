import { t } from "../i18n";
import { invoke } from "@tauri-apps/api/core";
import { Presets, equal, estimate, useTransfer, type Pair, type Library } from "./ModelPresets";
import { useEffect, useState } from "react";
import { api, type ModelStatus } from "../api";
import { cx } from "../cx";
import { describeDownload } from "../format";
import logo from "../logo";
import { ModelPicker, modelError } from "./ModelPicker";
import { Button } from "./Button";
import { LanguageSelect } from "./LanguageSelect";
import styles from "./SetupScreen.module.css";

interface Props {
  status: ModelStatus;
  leaving: boolean;
}

function describe(status: ModelStatus): string {
  switch (status.state) {
    case "awaitingConsent":
      return t("约 {0} MB，下载一次后离线使用", Math.round(status.total / 1e6));
    case "downloading":
      return describeDownload(status.done, status.total);
    case "verifying":
      return t("正在校验下载的文件…");
    case "finalizing":
      return t("正在完成设置…");
    case "starting":
      return t("正在启动…");
    case "preparing":
      return t("正在为您的显卡做准备…");
    case "ready":
      return t("已就绪");
    case "failed":
      return modelError(status.reason) + " " + t("模型准备失败：{0}", status.reason);
  }
}

export function SetupScreen({ status, leaving }: Props) {
  const failed = status.state === "failed";
  const downloading = status.state === "downloading";
  const asking = status.state === "awaitingConsent";
  const [busy, setBusy] = useState("");
  const [error, setError] = useState("");
  const [info, setInfo] = useState<Library>();
  const [choice, setChoice] = useState<Pair>();
  const transfer = useTransfer();
  useEffect(() => {
    if (!asking) return;
    let active = true;
    invoke<Library>("model_library").then(lib => {
      if (active) { setInfo(lib); setChoice(lib.active); }
    }).catch(e => { if (active) setError(String(e)); });
    return () => { active = false; };
  }, [asking]);
  const changed = info && choice && !equal(info.active, choice);
  const missing = info && choice && estimate(info, choice).missing;
  const percent = downloading && status.total > 0 ? Math.min(100, Math.floor((status.done / status.total) * 100)) : 0;
  const determinate = downloading || status.state === "ready";
  const step = asking ? t("准备搜索模型") : downloading ? t("正在下载模型…") : t("正在设置 EmbeddingGemma 2…");
  const approve = async () => {
    if (!info || !choice || busy) return;
    setError("");
    try {
      setBusy(t("正在下载模型…"));
      if (missing) await transfer.download(choice);
      if (changed) {
        setBusy(t("正在验证文字、图像和音频…"));
        await invoke("probe_models", { pair: choice, confirmed: false });
        await invoke("apply_models", { pair: choice });
      } else {
        await api.retryModelSetup();
      }
    } catch (e) {
      setError(String(e));
      setInfo(await invoke<Library>("model_library"));
    } finally {
      setBusy("");
    }
  };

  return (
    <div className={cx(styles.screen, leaving && styles.leaving)}>
      <div className={styles.language}><LanguageSelect /></div>
      <img className={styles.logo} src={logo} alt={t("寻微")} draggable={false} />
      <div className={cx(styles.block, (asking || failed) && styles.consent)}>
        <p className={styles.title} role="status" aria-live="polite">{failed ? t("未能完成搜索设置") : step}</p>
        {asking ? (
          <>
            {info && choice && <Presets info={info} pair={choice} choose={next => { setChoice(next); setError(""); }} disabled={!!busy} />}
            {changed && <p className={styles.detail}>{t("切换或切回时将重启并重新生成向量。期间暂停搜索，可能耗时较长，并占用额外磁盘、内存及显存。请保持索引文件可用。")}</p>}
            <ul className={styles.sources}>
              <li>{t("来源：Hugging Face")} <code>biantsh/mesa-models</code> · <code>ggml-org/embeddinggemma-2-GGUF</code> · EmbeddingGemma 2 + PP-OCRv6
              </li>
              <li>{t("许可：Apache-2.0（EmbeddingGemma 2 另须遵守 Gemma 禁止用途政策）")}</li>
              <li>{t("每个文件下载后都按内置的 SHA-256 校验；校验不通过的文件不会被使用")}</li>
              <li>{t("只下载模型文件，不上传任何内容；您的文件只在本机处理")}</li>
            </ul>
            {transfer.progress || (busy ? <p role="status">{busy}</p> :
              <Button variant="primary" className={styles.retry} onClick={approve} disabled={!choice}>
                {missing ? t("同意仅下载缺失文件") : changed ? t("重启并切换") : t("重试")}
              </Button>)}
            {error && <p role="alert" className={styles.error}>{modelError(error)}<br/><small>{error}</small></p>}
          </>
        ) : (
          <>
            {!failed && (
              <div
                className={cx(styles.track, !determinate && styles.indeterminate)}
                role="progressbar"
                aria-label={step}
                aria-valuemin={0}
                aria-valuemax={downloading ? status.total : undefined}
                aria-valuenow={downloading ? status.done : undefined}
                aria-valuetext={describe(status)}
              >
                <div className={styles.fill} style={determinate ? { width: `${status.state === "ready" ? 100 : percent}%` } : undefined} />
              </div>
            )}
            <p className={cx(styles.detail, failed && styles.error)}>{describe(status)}</p>
            {failed && (
              <Button variant="primary" className={styles.retry} onClick={() => api.retryModelSetup().catch(() => {})}>{t("重试")}</Button>
            )}
          </>
        )}
        {(asking || failed) && !busy && <ModelPicker setup onClose={setInfo} />}
      </div>
      {downloading && <p className={styles.note}>{t("模型只需下载一次。其他一切都留在您的电脑上。")}</p>}
    </div>
  );
}
