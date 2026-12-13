import type { LiveText } from "./i18n/liveText";
import { t } from "./i18n";
import { api, errorText, type Progress } from "./api";

export function useIndexControls(
  progress: Progress,
  onRefresh: () => Promise<void>,
  onError: (message: LiveText) => void,
) {
  const togglePause = async () => {
    try {
      await api.setIndexingPaused(!progress.paused, progress.generation);
    } catch (e) {
      onError(() => t("无法{0}索引。{1}", progress.paused ? t("继续") : t("暂停"), errorText(e)));
    }
    onRefresh();
  };

  const toggleTurbo = async () => {
    try {
      await api.setIndexingTurbo(!progress.turbo, progress.generation);
    } catch (e) {
      onError(() => t("无法更改索引速度。{0}", errorText(e)));
    }
    onRefresh();
  };

  return { togglePause, toggleTurbo };
}
