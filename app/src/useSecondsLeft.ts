import { useLayoutEffect, useState } from "react";
import type { Progress } from "./api";
import { addSample, speedOf, type Sample } from "./eta";
import { isStill } from "./indexStill";

const NOTHING: Progress = {
  generation: 0,
  name: "",
  queued: 0,
  counting: false,
  found: 0,
  done: 0,
  total: 0,
  paused: false,
  updating: false,
  refining: false,
  folders: [],
  turbo: false,
  heldUntil: null,
};

export function useSecondsLeft(progress: Progress | null): number | null {
  const { generation, done, total, counting, turbo, refining } = progress ?? NOTHING;
  const paused = isStill(progress ?? NOTHING);
  const [samples, setSamples] = useState<Sample[]>([]);
  useLayoutEffect(() => {
    if (paused || counting || done >= total) {
      setSamples([]);
      return;
    }
    const sample = { t: Date.now(), generation, done, total, turbo, refining };
    setSamples((current) => addSample(current, sample));
  }, [generation, done, total, paused, counting, turbo, refining]);
  const speed = speedOf(samples);
  if (paused || counting || speed === null || done >= total) return null;
  return (total - done) / speed;
}
