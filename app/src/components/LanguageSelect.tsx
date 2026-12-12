import { useState } from "react";
import { api, errorText } from "../api";
import { languagePreference, t, useLanguage, type Language } from "../i18n";
import styles from "./LanguageSelect.module.css";

/** The same persisted preference is available before download consent and in Settings. */
export function LanguageSelect() {
  useLanguage();
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");
  async function change(choice: Language) {
    setSaving(true);
    setError("");
    try { await api.setLanguage(choice); }
    catch (e) { setError(errorText(e)); }
    finally { setSaving(false); }
  }
  return <div className={styles.field}>
    <select className={styles.select} aria-label={t("界面语言")} value={languagePreference()} disabled={saving}
      onChange={(event) => void change(event.target.value as Language)}>
      <option value="system">{t("跟随系统")}</option>
      <option value="zh-CN" lang="zh-CN">简体中文</option>
      <option value="zh-HK" lang="zh-HK">繁體中文（港澳地區）</option>
      <option value="zh-TW" lang="zh-TW">繁體中文（台灣地區）</option>
      <option value="en" lang="en">English</option>
      <option value="ja" lang="ja">日本語</option>
    </select>
    {error && <span className={styles.error} role="alert">{error}</span>}
  </div>;
}
