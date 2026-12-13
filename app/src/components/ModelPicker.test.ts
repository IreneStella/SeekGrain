import { afterEach, expect, it } from "vitest";
import { setLanguageState, t } from "../i18n";
import { modelError } from "./ModelPicker";

afterEach(() => setLanguageState(["system", "zh-CN"]));

it.each(["zh-CN", "zh-HK", "zh-TW", "en", "ja"] as const)("separates download and inference errors in %s", lang => {
  setLanguageState([lang, lang]);
  const cases = [
    ["DOWNLOAD_PROXY_CONFIG", "无法获取可用的代理。请检查 Windows 或环境变量中的 HTTP/HTTPS 代理设置。"],
    ["DOWNLOAD_PROXY_AUTH", "代理要求身份验证（407）。请确认代理允许连接模型下载站点后重试。"],
    ["DOWNLOAD_PROXY_TIMEOUT", "通过代理下载模型超时。请检查代理能否访问 Hugging Face 及其文件下载域名。"],
    ["DOWNLOAD_PROXY_CONNECT", "无法通过代理下载模型。请检查代理是否可用，能否连接 Hugging Face 及其文件下载域名。"],
    ["DOWNLOAD_TIMEOUT", "模型下载超时。请检查网络和代理设置后重试。"],
    ["DOWNLOAD_TLS", "无法建立安全连接。请检查系统时间和代理的证书设置。"],
    ["DOWNLOAD_REDIRECT", "模型下载重定向异常，已停止下载。请检查网络或代理后重试。"],
    ["DOWNLOAD_RANGE", "服务器返回的续传范围不正确。请重试，若问题持续，请重启寻微后重新下载。"],
    ["DOWNLOAD_HTTP 503", "模型下载失败。请检查网络及代理能否访问 Hugging Face，稍后重试。"],
    ["The downloaded file x.gguf is damaged", "下载的模型未通过 SHA-256 校验，请重新下载。"],
  ] as const;
  for (const [reason, key] of cases) {
    expect(modelError(reason)).toBe(t(key));
    if (lang !== "zh-CN") expect(t(key)).not.toBe(key);
  }
  expect(modelError("The download didn't finish. (DOWNLOAD_TIMEOUT)")).toBe(modelError("DOWNLOAD_TIMEOUT"));
  expect(modelError("DOWNLOAD_INTERRUPTED")).toBe(modelError("DOWNLOAD_CONNECT"));
  expect(modelError("embedding server timeout")).toBe(t("多模态验证失败，请检查模型和运行环境。"));
  expect(modelError("Download cancelled")).toBe(t("下载已取消。重新同意后可在本次运行中续传。"));
});
