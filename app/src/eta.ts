import { t } from "./i18n";
export interface Sample {
  t: number;
  done: number;
  turbo: boolean;
  generation: number;
  refining: boolean;
  total: number;
}

export const WINDOW_MS = 30_000;
const MIN_SPAN_MS = 4_000;

export function addSample(samples: Sample[], sample: Sample): Sample[] {
  const last = samples[samples.length - 1];
  const reset = last && (
    sample.generation !== last.generation || sample.refining !== last.refining ||
    sample.turbo !== last.turbo || sample.total !== last.total || sample.done < last.done
  );
  const kept = reset ? [] : samples.slice();
  kept.push(sample);
  const cutoff = sample.t - WINDOW_MS;
  while (kept.length > 2 && kept[1].t < cutoff) kept.shift();
  return kept;
}

export function speedOf(samples: Sample[]): number | null {
  if (samples.length < 2) return null;
  const first = samples[0];
  const last = samples[samples.length - 1];
  const span = last.t - first.t;
  const files = last.done - first.done;
  if (span < MIN_SPAN_MS || files <= 0) return null;
  return files / (span / 1000);
}

export function formatEta(seconds: number | null, long = false): string | null {
  if (seconds === null || !Number.isFinite(seconds)) return null;
  if (seconds < 45) return long ? t("剩余不到 1 分钟") : t("剩余 < 1 分钟");
  const minutes = Math.round(seconds / 60);
  if (minutes < 60) return t("剩余 {0} 分钟", minutes);
  const hours = Math.floor(minutes / 60);
  const rest = minutes % 60;
  return rest === 0 ? t("剩余 {0} 小时", hours) : t("剩余 {0} 小时 {1} 分钟", hours, rest);
}
