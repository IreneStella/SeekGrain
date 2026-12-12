import { useLiveText } from "./i18n/liveText";
import { t } from "./i18n";
import { useCallback, useEffect, useState } from "react";
import { api, errorText, type Settings } from "./api";

export function useSwitchSetting(read: (settings: Settings) => boolean, write: (enabled: boolean) => Promise<void>, askAgainWhile?: boolean) {
  const [enabled, setEnabled] = useState<boolean | null>(null);
  const [pending, setPending] = useState<boolean | null>(null);
  const [error, setError] = useLiveText();

  useEffect(() => {
    let cancelled = false;
    api
      .getSettings()
      .then((settings) => !cancelled && setEnabled(read(settings)))
      .catch((e) => !cancelled && setError(() => t("无法读取设置。{0}", errorText(e))));
    return () => {
      cancelled = true;
    };
  }, []);

  useEffect(() => {
    if (!askAgainWhile) return;
    let cancelled = false;
    const ask = () =>
      void api
        .getSettings()
        .then((settings) => !cancelled && setEnabled(read(settings)))
        .catch(() => {});
    ask();
    window.addEventListener("focus", ask);
    return () => {
      cancelled = true;
      window.removeEventListener("focus", ask);
    };
  }, [askAgainWhile]);

  const change = useCallback(
    async (next: boolean) => {
      setError(null);
      setPending(next);
      try {
        await write(next);
        setEnabled(next);
      } catch (e) {
        setError(errorText(e));
      } finally {
        setPending(null);
      }
    },
    [write],
  );

  return { enabled, pending, error, change };
}
