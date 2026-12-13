import { invoke } from "@tauri-apps/api/core";
import { useState } from "react";
import { X } from "lucide-react";
import { t } from "../i18n";
import { Button } from "./Button";
import { IconButton } from "./IconButton";
import { Modal } from "./Modal";
import styles from "./ModelPicker.module.css";

import { Presets, estimate, mib, useTransfer, type Pair, type Library, type Entry } from "./ModelPresets";

export function modelError(reason: string) {
  if (/DOWNLOAD_PROXY_CONFIG/.test(reason)) return t("无法获取可用的代理。请检查 Windows 或环境变量中的 HTTP/HTTPS 代理设置。");
  if (/DOWNLOAD_PROXY_AUTH/.test(reason)) return t("代理要求身份验证（407）。请确认代理允许连接模型下载站点后重试。");
  if (/DOWNLOAD_PROXY_TIMEOUT/.test(reason)) return t("通过代理下载模型超时。请检查代理能否访问 Hugging Face 及其文件下载域名。");
  if (/DOWNLOAD_PROXY_CONNECT/.test(reason)) return t("无法通过代理下载模型。请检查代理是否可用，能否连接 Hugging Face 及其文件下载域名。");
  if (/DOWNLOAD_TIMEOUT/.test(reason)) return t("模型下载超时。请检查网络和代理设置后重试。");
  if (/DOWNLOAD_TLS/.test(reason)) return t("无法建立安全连接。请检查系统时间和代理的证书设置。");
  if (/DOWNLOAD_REDIRECT/.test(reason)) return t("模型下载重定向异常，已停止下载。请检查网络或代理后重试。");
  if (/DOWNLOAD_RANGE/.test(reason)) return t("服务器返回的续传范围不正确。请重试，若问题持续，请重启寻微后重新下载。");
  if (/DOWNLOAD_(CONNECT|HTTP|INTERRUPTED)/.test(reason)) return t("模型下载失败。请检查网络及代理能否访问 Hugging Face，稍后重试。");
  if (/The downloaded file .* is damaged/.test(reason)) return t("下载的模型未通过 SHA-256 校验，请重新下载。");
  if (/cancelled/i.test(reason)) return t("下载已取消。重新同意后可在本次运行中续传。");
  if (/experimental|not approved/i.test(reason)) return t("请确认实验性模型来源，再重新验证并启用。");
  if (/space|enough room|os error 112/i.test(reason)) return t("磁盘空间不足或无法确认，请释放空间后重试。");
  if (/sha-256 mismatch|missing, oversized|os error (2|3|32)\b/i.test(reason)) return t("文件缺失、损坏或不可读，请重新导入可信副本。");
  if (/gguf|tensor|tokenizer|projector|projection|mismatch|model folder/i.test(reason)) return t("请选择兼容的 GGUF 或指定 OCR 文件。");
  if (/select |linked model/i.test(reason)) return t("请选择本机普通文件，每批最多 16 个、共 3 GB。");
  if (/busy/i.test(reason)) return t("请等待当前任务完成再切换。");
  if (/768|cross-modal|embedding server|probe|timeout/i.test(reason)) return t("多模态验证失败，请检查模型和运行环境。");
  return t("请检查文件访问权限及模型组合后重试。");
}

export function ModelPicker({ setup = false, onClose }: { setup?: boolean; onClose?: (info: Library) => void }) {
  const transfer = useTransfer();
  const [open, setOpen] = useState(false);
  const [library, setLibrary] = useState<Library>();
  const [pair, setPair] = useState<Pair>();
  const [imported, setImported] = useState<Entry[]>([]);
  const [busy, setBusy] = useState("");
  const [error, setError] = useState("");
  const [verified, setVerified] = useState(false);
  const [confirmed, setConfirmed] = useState(false);

  const run = async (label: string, work: () => Promise<void>) => {
    setBusy(label);
    setError("");
    try {
      await work();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy("");
    }
  };
  const choose = (next: Pair) => {
    setPair(next);
    setVerified(false);
    setConfirmed(false);
    setError("");
  };
  const refresh = async (files: Entry[], from?: Pair) => {
    const info = await invoke<Library>("model_library");
    const next = [...(from ?? info.active)] as Pair;
    for (const file of files) if (file.slot < 2) next[file.slot] = file.hash;
    setLibrary(info);
    setImported(files);
    choose(next);
  };
  const show = () => {
    setOpen(true);
    setLibrary(undefined);
    void run(t("正在检查本地文件…"), () => refresh([]));
  };
  const pick = (folder: boolean) => run(t("正在检查本地文件…"), async () => {
    setImported([]);
    setVerified(false);
    let files: Entry[];
    try {
      files = await invoke<Entry[]>("import_models", { folder });
    } catch (reason) {
      // A batch can fail after some files were safely copied.
      await refresh([], pair);
      throw reason;
    }
    if (files.length) await refresh(files, pair);
  });
  const complete = () => run(t("正在下载模型…"), async () => {
    if (!pair) return;
    try {
      await transfer.download(pair);
    } finally {
      await refresh([], pair);
    }
  });
  const verify = () => run(t("正在验证文字、图像和音频…"), async () => {
    await invoke("probe_models", { pair, confirmed });
    setVerified(true);
  });
  const apply = () => run(t("正在启动…"), async () => {
    await invoke("apply_models", { pair });
  });
  const close = () => {
    if (busy) return;
    if (library) onClose?.(library);
    setOpen(false);
  };
  const same = pair?.join() === library?.active.join();
  const standard = pair?.join() === library?.default.join();
  const smaller = pair && library && pair[0] === library.q4 && pair[1] === library.default[1];
  const high = pair?.join() === library?.high.join();
  const unknown = !standard && !smaller && !high;
  const exists = (i: number, hash: string) => library?.entries.some(e => e.slot === i && e.hash === hash);
  const missing = library && pair && estimate(library, pair).missing;
  const recover = library && (library.ocr < 3 || library.active.some((hash, i) => !exists(i, hash)));
  return (
    <>
      <Button variant="secondary" data-model-picker onClick={show}>{setup ? t("使用本地模型") : t("模型配置")}</Button>
      <Modal open={open} onClose={close} label={t("模型配置")} className={styles.dialog} focusCard>
        <section className={styles.body}>
          <header><h2>{t("模型配置")}</h2><IconButton label={t("关闭窗口")} onClick={close}><X size={18}/></IconButton></header>
          <p>{t("导入会另占磁盘空间，相同内容可复用。原件保持不变。")}</p>
          <div className={styles.actions}>
            <Button variant="secondary" disabled={!!busy} onClick={() => pick(false)}>{t("选择文件")}</Button>
            <Button variant="secondary" disabled={!!busy} onClick={() => pick(true)}>{t("选择模型目录")}</Button>
            {library && <Button variant="neutral" disabled={!!busy || standard} onClick={() => choose(library.default)}>{t("恢复默认选择")}</Button>}
          </div>
          {library && pair && <>
            <Presets info={library} pair={pair} choose={choose} disabled={!!busy} />
            {recover && <p>{t("重新导入相同哈希的文件可保留索引。选择其他组合将重建向量。")}</p>}
            {imported.length > 0 && <p role="status">{t("新增 {0} MiB，复用 {1} 个文件。", mib(imported.reduce((n, e) => n + (e.copied ? e.bytes : 0), 0)), imported.filter(e => !e.copied).length)}</p>}
            <div className={styles.panel}>
              <div className={styles.line}><strong>EmbeddingGemma 2</strong><span>256D · OCR {library.ocr}/3</span></div>
              {[0, 1].map(i => {
                const options = library.entries.filter(e => e.slot === i);
                for (const hash of new Set([library.default[i], library.high[i], library.active[i]])) {
                  if (!exists(i, hash)) options.push({ slot: i, hash, bytes: 0, kind: (hash === library.default[i] ? "Q8_0 · " : hash === library.high[i] ? "BF16 · " : hash === library.q4 ? "Q4_K_M · " : "") + t("缺少或损坏") });
                }
                return <label className={styles.line} key={i}>
                  {i === 0 ? t("主模型") : t("图像与音频投影")}
                  <select value={pair[i]} disabled={!!busy} title={"SHA-256 " + pair[i]} onChange={event => {
                    const next = [...pair] as Pair;
                    next[i] = event.target.value;
                    choose(next);
                  }}>
                    {options.map(e => <option key={e.hash} value={e.hash}>
                      {e.kind}{e.bytes ? " · " + mib(e.bytes) + " MiB" : ""} · {e.hash.slice(0, 10)}{e.hash === library.active[i] ? " · " + t("当前使用") : ""}
                    </option>)}
                  </select>
                </label>;
              })}
              <span>{pair.map((h, i) => h === library.default[i] || h === library.high[i] ? "ggml-org" : h === library.q4 ? "prithivMLmods" : t("来源未核实")).join(" + ")}</span>
              {library.missing_ocr.length > 0 && <span>OCR · {t("缺少或损坏")} · {library.missing_ocr.map(([name]) => name).join(", ")}</span>}
              <details><summary>SHA-256</summary>{pair.map(h => <code key={h}>{h}</code>)}</details>
            </div>
            {unknown ? <div className={styles.risk}>
              <p>{t("实验性组合。未知来源的模型可能危及安全或降低检索质量。哈希不能证明来源，兼容性验证也不能保证安全。")}</p>
              <label><input type="checkbox" disabled={!!busy} checked={confirmed} onChange={e => { setConfirmed(e.target.checked); setVerified(false); }} /> {t("我信任这两个文件的来源，同意在本机试运行")}</label>
            </div> : <p>{high ? t("高精度（正式支持）") : standard ? t("默认组合（正式支持）") : t("小体积主模型（正式支持）")}</p>}
            {missing && <p>{t("来源：Hugging Face")} biantsh/mesa-models · ggml-org/embeddinggemma-2-GGUF<br/>{t("许可：Apache-2.0（EmbeddingGemma 2 另须遵守 Gemma 禁止用途政策）")}</p>}
            {verified && <strong>{t("已通过文字、图像和音频测试。")}</strong>}
            {!same && <p>{t("切换或切回时将重启并重新生成向量。期间暂停搜索，可能耗时较长，并占用额外磁盘、内存及显存。请保持索引文件可用。")}</p>}
            <div className={styles.actions}>
              {missing && <Button variant="primary" disabled={!!busy} onClick={complete}>{t("同意仅下载缺失文件")}</Button>}
              {verified ? <Button variant="primary" disabled={!!busy} onClick={apply}>{same ? t("重启并复用索引") : t("重启并切换")}</Button>
                : <Button variant={missing ? "secondary" : "primary"} disabled={!!busy || library.ocr < 3 || (unknown && !confirmed) || pair.some((hash,i) => !exists(i,hash))} onClick={verify}>{t("验证组合")}</Button>}
            </div>
          </>}
          {transfer.progress}
          {busy && !transfer.progress && <p role="status">{busy}</p>}
          {error && <p className={styles.error} role="alert">{modelError(error)}<br/><small>{error}</small></p>}
        </section>
      </Modal>
    </>
  );
}
